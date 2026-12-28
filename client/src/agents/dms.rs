//! A personal agent answering NIP-17 DMs with its own key (#458). DMs never
//! touch a gateway (trap 7), so this runs only on its creator's side.

use gromi_rt::clock::Instant;
use std::collections::{HashMap, HashSet, VecDeque};

use chrono::Utc;
use gromi_agent::{
    AgentConfig, Harness, HarnessError, Ledger, Prompt, Reply, Role, Slot, Status, Turn,
    system_prompt,
};
use secp256k1::SecretKey;
use tokio::task::JoinSet;

use crate::nostr::relay::{Filter, RelayEvent, RelayPool};
use crate::nostr::{event, nip17, nip59};

const HISTORY: usize = 20;
/// Older than the loop by more than this is backlog the relays replay on
/// connect, already answered or not worth answering now.
const BACKLOG_SECS: i64 = 60;
/// NIP-59 backdates a wrap by up to two days, so `since` reaches that far.
const WRAP_JITTER_SECS: i64 = 2 * 24 * 3600;

fn shareable_image(d: &crate::nostr::dm_image::Descriptor) -> bool {
    !d.view_once
        && !d.preview.as_deref().is_some_and(|p| p.view_once)
        && matches!(
            d.mime.as_str(),
            "image/jpeg" | "image/png" | "image/gif" | "image/webp"
        )
}

async fn avatar_url(
    secret: &SecretKey,
    picture: Option<(String, String, String)>,
) -> Option<String> {
    use crate::nostr::profile::{Picture, share_picture};
    let (server, owner, name) = picture?;
    let data = gromi_rt::task::spawn_blocking(move || {
        let bytes = super::store::picture(&owner, &name)?;
        Some(crate::image_edit::to_data_url(
            &bytes,
            crate::agent_editor::picture_mime(&bytes)?,
        ))
    })
    .await
    .ok()??;
    match share_picture(
        Some(&server),
        secret,
        Some(&data),
        &Picture::Unshared,
        Utc::now().timestamp(),
    )
    .await
    {
        Picture::Blob { url, .. } => Some(url),
        _ => None,
    }
}

fn metadata(name: &str, provider: &str, model: &str, picture: Option<String>) -> String {
    let mut data = serde_json::json!({
        "name": name,
        "about": format!("AI agent. What it reads is sent to {provider} ({model})."),
        "bot": true,
    });
    if let Some(url) = picture {
        data["picture"] = url.into();
    }
    data.to_string()
}

/// One relay pool for the session (trap 33), on the creator's own DM relays,
/// answering only `allowed`. Runs until the task is dropped.
#[allow(clippy::too_many_arguments)]
pub async fn answer_dms<H: Harness + Clone>(
    ledger: Ledger,
    secret: SecretKey,
    config: AgentConfig,
    harness: H,
    allowed: HashMap<String, String>,
    relays: Vec<String>,
    picture: Option<(String, String, String)>,
    report: impl Fn(Status) + Send + 'static,
) {
    let me = event::xonly_hex(&secret);
    let started = Utc::now().timestamp();
    report(Status::Connecting);
    let (pool, mut events) =
        RelayPool::connect_with_wakeups(relays.clone(), crate::nostr::wakeups());
    pool.publish(nip17::dm_relay_list(&secret, &relays, started));
    let upload = avatar_url(&secret, picture);
    tokio::pin!(upload);
    let mut published = false;
    pool.subscribe(
        "agent-dm",
        vec![Filter {
            kinds: Some(vec![nip59::KIND_GIFT_WRAP]),
            p: Some(vec![me.clone()]),
            since: Some(started - WRAP_JITTER_SECS),
            ..Default::default()
        }],
    );

    let mut history: HashMap<String, VecDeque<Turn>> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut replies: JoinSet<(String, String, Result<Reply, HarnessError>, Slot)> = JoinSet::new();
    let mut online = false;
    loop {
        tokio::select! {
            url = &mut upload, if !published => {
                let content = metadata(&config.name, &config.model.provider_label, &config.model.model, url);
                pool.publish(event::sign_with(&secret, started, 0, Vec::new(), content));
                published = true;
            }
            ev = events.recv() => {
                let Some(ev) = ev else { return };
                match ev {
                    RelayEvent::Connected(_) if !online => {
                        online = true;
                        report(Status::Online);
                    }
                    RelayEvent::Event { event: gift, .. } if gift.kind == nip59::KIND_GIFT_WRAP => {
                        let Ok(rumor) = nip59::unwrap(&secret, &gift) else { continue };
                        let picture = rumor.kind == crate::nostr::dm_image::KIND && harness.accepts_images();
                        if (rumor.kind != nip17::KIND_CHAT && !picture)
                            || rumor.pubkey == me
                            || rumor.created_at < started - BACKLOG_SECS
                            || !seen.insert(rumor.id.clone())
                        {
                            continue;
                        }
                        let Ok(msg) = nip17::open_rumor(&me, &rumor) else { continue };
                        let Some(name) = allowed.get(&msg.author) else { continue };
                        let image = if picture {
                            let Ok(d) = crate::nostr::dm_image::Descriptor::parse(&rumor) else { continue };
                            if msg.view_once || !shareable_image(&d) { continue; }
                            Some((me.clone(), d))
                        } else { None };
                        let today = Utc::now().date_naive();
                        let slot = match ledger.admit(&msg.author, None, Instant::now(), today) {
                            Ok(slot) => slot,
                            Err((refusal, notify)) => {
                                if notify {
                                    send(&pool, &secret, &me, &msg.author, refusal.notice(), &msg.id);
                                }
                                continue;
                            }
                        };
                        let turns = history.entry(msg.author.clone()).or_default();
                        let text = format!("{name}: {}", msg.content);
                        remember(turns, Role::User, text.clone());
                        let prompt = Prompt {
                            system: system_prompt(&config),
                            turns: if picture { vec![Turn { role: Role::User, text }] } else { alternating(turns) },
                        };
                        let (h, peer, id) = (harness.clone(), msg.author.clone(), msg.id.clone());
                        replies.spawn(async move {
                            let result = if let Some((owner, descriptor)) = image {
                                match gromi_rt::time::timeout(std::time::Duration::from_secs(30),crate::nostr::dm_image::receive(&owner, &descriptor)).await {
                                    Ok(Ok(url)) => h.reply_with_image(prompt, url).await,
                                    _ => Err(HarnessError::Network("Image unavailable".into())),
                                }
                            } else {
                                h.reply(prompt).await
                            };
                            (peer, id, result, slot)
                        });
                    }
                    _ => {}
                }
            }
            Some(Ok((peer, id, result, slot))) = replies.join_next(), if !replies.is_empty() => {
                let tokens = match &result {
                    Ok(r) => r.tokens,
                    Err(e) => e.tokens(),
                };
                slot.finish(tokens, None, Utc::now().date_naive());
                let text = match result {
                    Ok(r) => r.text,
                    Err(HarnessError::Refused { .. }) => "I can't help with that one.".to_string(),
                    Err(e) => {
                        tracing::warn!(error = %e, "agent DM reply failed");
                        "I couldn't reach my model just now. Try again in a bit.".to_string()
                    }
                };
                if let Some(turns) = history.get_mut(&peer) {
                    remember(turns, Role::Assistant, text.clone());
                }
                send(&pool, &secret, &me, &peer, &text, &id);
            }
        }
    }
}

fn remember(turns: &mut VecDeque<Turn>, role: Role, text: String) {
    turns.push_back(Turn { role, text });
    while turns.len() > HISTORY {
        turns.pop_front();
    }
}

/// Providers want user and assistant to alternate, starting with the user.
fn alternating(turns: &VecDeque<Turn>) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for t in turns.iter().skip_while(|t| t.role == Role::Assistant) {
        match out.last_mut() {
            Some(prev) if prev.role == t.role => {
                prev.text.push('\n');
                prev.text.push_str(&t.text);
            }
            _ => out.push(t.clone()),
        }
    }
    out
}

/// Only to the peer: the agent has no other device that needs a copy.
fn send(pool: &RelayPool, secret: &SecretKey, me: &str, peer: &str, text: &str, reply_to: &str) {
    let now = Utc::now().timestamp();
    let rumor = nip17::chat_rumor(me, peer, text, Some(reply_to), &[], now);
    match nip59::wrap(secret, peer, &rumor, now) {
        Ok(gift) => pool.publish(gift),
        Err(e) => tracing::warn!(error = %e, "agent DM not wrapped"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_once_and_files_stay_out_of_the_agent() {
        let (mut d, _) = crate::nostr::dm_image::encrypt("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        assert!(shareable_image(&d));
        d.view_once = true;
        assert!(!shareable_image(&d));
        d.view_once = false;
        d.mime = "application/octet-stream".into();
        assert!(!shareable_image(&d));
    }

    #[test]
    fn kind_zero_only_advertises_a_shared_picture() {
        for picture in [None, Some("https://example.com/hash".to_string())] {
            let body = metadata("helper", "local", "test", picture.clone());
            let data: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                data.get("picture").map(|v| v.as_str().unwrap()),
                picture.as_deref()
            );
            assert_eq!(data["bot"], true);
            assert_eq!(data["name"], "helper");
        }
    }

    #[test]
    fn a_conversation_alternates_and_keeps_only_the_recent_turns() {
        let mut turns = VecDeque::new();
        remember(&mut turns, Role::Assistant, "stray".into());
        for i in 0..30 {
            remember(&mut turns, Role::User, format!("q{i}"));
            remember(&mut turns, Role::User, format!("q{i} again"));
            remember(&mut turns, Role::Assistant, format!("a{i}"));
        }
        assert_eq!(turns.len(), HISTORY);
        let out = alternating(&turns);
        assert_eq!(out[0].role, Role::User);
        assert!(out.windows(2).all(|w| w[0].role != w[1].role));
        assert!(out.last().unwrap().text.starts_with("a29"));
    }
}
