//! What the composer and a message's menu decide, apart from drawing them: the
//! emoji tables, recent picks, and sending to a DM, which goes to the relays (trap 7).

use crate::nostr::service::{NostrCmd, NostrTx};
use crate::protocol::{ClientMessage, GuildEmoji, Id};
use crate::settings::ClientSettings;
use crate::state::AppState;
use crate::store::{Store, prelude::*};

/// Named so `:fi` can offer 🔥. Names follow the usual shortcode set.
#[rustfmt::skip]
/// Every emoji in Unicode 14 and earlier, in CLDR order, as `(glyph, name)`:
/// later ones draw as empty boxes on Android 12L and macOS 12, which we support.
pub(crate) static EMOJIS: std::sync::LazyLock<Vec<(&'static str, &'static str)>> =
    std::sync::LazyLock::new(|| EMOJI_TABLE.iter().map(|(e, n, _)| (*e, *n)).collect());

pub(crate) static EMOJI_TABLE: std::sync::LazyLock<
    Vec<(&'static str, &'static str, emojis::Group)>,
> = std::sync::LazyLock::new(|| {
    let mut seen = std::collections::HashSet::new();
    emojis::iter()
        .filter(|e| e.unicode_version() <= emojis::UnicodeVersion::new(14, 0))
        .filter_map(|e| {
            // A name is a list key and a search term, so it must be unique.
            let name = e
                .shortcodes()
                .find(|c| {
                    c.len() >= 2
                        && c.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                })
                .or(e.shortcode())?;
            seen.insert(name).then_some((e.as_str(), name, e.group()))
        })
        .collect()
});

pub(crate) const DM_OUTBOX_FULL: &str =
    "Too many messages await delivery. Your draft has been kept; retry a failed message first.";

pub(crate) fn dm_has_room(s: &AppState) -> bool {
    crate::nostr::outbox::has_room(s.dm_pending, 1)
}

pub(crate) const QUICK_REACTIONS: &[&str] = &["👍", "❤️", "😂", "🎉", "🔥", "👀", "🙏", "✅"];

pub(crate) fn note_emoji_used(mut settings: Store<ClientSettings>, emoji: &str) {
    let mut next = settings.peek().clone();
    next.note_emoji_used(emoji);
    settings.set(next.clone());
    crate::settings::save(&next);
}

/// The four reactions a message's menu offers: the latest this conversation
/// accepts, topped up from `QUICK_REACTIONS`. Each is the emoji and its picture, if any.
pub(crate) fn quick_reactions(
    recent: &[String],
    customs: &[GuildEmoji],
    url: impl Fn(&GuildEmoji) -> String,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::with_capacity(4);
    for e in recent {
        let picked = match e.strip_prefix(':').and_then(|e| e.strip_suffix(':')) {
            Some(code) => customs
                .iter()
                .find(|g| g.shortcode == code)
                .map(|g| (e.clone(), url(g))),
            None => EMOJIS
                .iter()
                .any(|(u, _)| u == e)
                .then(|| (e.clone(), String::new())),
        };
        out.extend(picked);
        if out.len() == 4 {
            return out;
        }
    }
    for e in QUICK_REACTIONS {
        if out.len() == 4 {
            break;
        }
        if !out.iter().any(|(o, _)| o == e) {
            out.push((e.to_string(), String::new()));
        }
    }
    out
}

/// The emoji a composer may offer: the guild's in a guild channel, the
/// person's saved ones in a DM. The urls are whatever the media cache holds
/// right now.
pub(crate) fn guild_emojis_of(
    s: &AppState,
    channel_id: Id,
) -> (Vec<GuildEmoji>, std::collections::HashMap<String, String>) {
    let gid = s
        .channels
        .iter()
        .find(|c| c.id == channel_id)
        .map(|c| c.guild_id);
    let list = match gid {
        Some(g) => s.emojis_of(g).to_vec(),
        None if s.dm_of(channel_id).is_some() => s
            .saved_emoji
            .iter()
            .map(|e| GuildEmoji {
                id: e.guild_id,
                guild_id: e.guild_id,
                shortcode: e.shortcode.clone(),
                image: e.image.clone(),
                added_by: String::new(),
                created_ms: 0,
            })
            .collect(),
        None => Vec::new(),
    };
    let urls = list
        .iter()
        .filter_map(|e| {
            s.emoji_images
                .get(&e.image)
                .map(|u| (e.image.clone(), u.clone()))
        })
        .collect();
    (list, urls)
}

/// What a held message draws its emoji with: the blob url once there is one,
/// else the local picture. Check inline limits again before sending.
fn preview_emoji(s: &AppState, channel_id: Id, content: &str) -> Option<Vec<(String, String)>> {
    let (list, urls) = guild_emojis_of(s, channel_id);
    let mut out: Vec<(String, String)> = Vec::new();
    for piece in crate::emoji::split_shortcodes(content) {
        let crate::emoji::Piece::Shortcode(code) = piece else {
            continue;
        };
        if out.iter().any(|(c, _)| c == code) {
            continue;
        }
        let Some(e) = list.iter().find(|e| e.shortcode == code) else {
            continue;
        };
        let url = s
            .saved_emoji_of(&e.image)
            .and_then(|saved| saved.blossom_url.clone())
            .or_else(|| urls.get(&e.image).cloned())?;
        out.push((code.to_string(), url));
    }
    Some(out)
}

/// One per conversation, outliving the composer: a send waiting on an upload
/// still has to go first after the person switches chats.
pub(crate) fn dm_send_queue(channel_id: Id) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static QUEUES: std::sync::OnceLock<
        parking_lot::Mutex<std::collections::HashMap<Id, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    QUEUES
        .get_or_init(Default::default)
        .lock()
        .entry(channel_id)
        .or_default()
        .clone()
}

/// The NIP-30 tags a DM's text carries, and the codes too large to: a saved
/// emoji's blob url once it has one, else its picture inline.
pub(crate) fn dm_emoji_tags(
    s: &AppState,
    channel_id: Id,
    text: &str,
) -> (Vec<(String, String)>, Vec<String>) {
    let (list, urls) = guild_emojis_of(s, channel_id);
    crate::emoji::dm_emoji_tags(text, |code| {
        let e = list.iter().find(|e| e.shortcode == code)?;
        s.saved_emoji_of(&e.image)
            .and_then(|saved| saved.blossom_url.clone())
            .or_else(|| urls.get(&e.image).cloned())
    })
}

/// `dm_emoji_tags`, telling the person which codes go as text.
pub(crate) fn dm_send_emoji(
    mut state: Store<AppState>,
    channel_id: Id,
    text: &str,
) -> Vec<(String, String)> {
    let (emoji, skipped) = dm_emoji_tags(&state.peek(), channel_id, text);
    if !skipped.is_empty() {
        let names: Vec<String> = skipped.iter().map(|c| format!(":{c}:")).collect();
        state.write().error_toast = Some(format!(
            "{} too large to send in a DM — sent as text.",
            names.join(", ")
        ));
    }
    emoji
}

fn send_dm(
    mut state: Store<AppState>,
    nostr: &NostrTx,
    peer: String,
    content: String,
    reply_event: Option<String>,
    emoji: Vec<(String, String)>,
) -> bool {
    if !nostr.try_send(NostrCmd::Send {
        peer,
        text: content,
        reply_to: reply_event,
        emoji,
        replaces: None,
    }) {
        state.write().error_toast =
            Some("The message service is unavailable. Your draft has been kept.".into());
        return false;
    }
    true
}

/// A DM reaction with a saved emoji carries its picture (NIP-30): the one
/// already drawn on the message, else the blob server's copy, uploaded on
/// first use like a message's, else the picture inline if it is small enough.
pub(crate) fn react_in_dm(
    mut state: Store<AppState>,
    settings: Store<ClientSettings>,
    nostr: NostrTx,
    secret: Option<secp256k1::SecretKey>,
    channel_id: Id,
    message_id: Id,
    emoji: String,
) {
    let send = move |nostr: &NostrTx, emoji: String, picture| {
        nostr.send(NostrCmd::React {
            channel_id,
            message_id,
            emoji,
            picture,
        });
    };
    let Some(code) = crate::nostr::reactions::custom_code(&emoji).map(str::to_owned) else {
        return send(&nostr, emoji, None);
    };
    let (held, saved) = {
        let s = state.peek();
        let held = s
            .dm_reactions
            .picture(channel_id, message_id, &emoji)
            .map(str::to_owned);
        let saved = s.saved_emoji.iter().find(|e| e.shortcode == code).map(|e| {
            let data = s
                .emoji_images
                .get(&e.image)
                .filter(|d| d.starts_with("data:"))
                .cloned();
            (e.image.clone(), e.blossom_url.clone(), data)
        });
        (held, saved)
    };
    let (image, data) = match (held, saved) {
        (Some(url), _) | (None, Some((_, Some(url), _))) => return send(&nostr, emoji, Some(url)),
        (None, Some((image, None, Some(data)))) => (image, data),
        _ => return send(&nostr, emoji, None),
    };
    let inline = (data.len() <= crate::emoji::DM_INLINE_MAX).then(|| data.clone());
    let server = settings.peek().emoji_blob_server.clone();
    let (Some(server), Some(secret)) = (server, secret) else {
        if inline.is_none() {
            state.write().error_toast = Some(format!(
                ":{code}: is too large to react with in a DM without a blob server."
            ));
        }
        return send(&nostr, emoji, inline);
    };
    crate::service_task::spawn_forever(async move {
        let now = chrono::Utc::now().timestamp();
        let picture = match crate::nostr::blossom::upload(&server, &secret, &data, now).await {
            Ok(url) => {
                let mut s = state.write();
                if let Some(e) = s.saved_emoji.iter_mut().find(|e| e.image == image) {
                    e.blossom_url = Some(url.clone());
                }
                Some(url)
            }
            Err(why) => {
                state.write().error_toast = Some(format!("Couldn't upload :{code}: — {why}."));
                inline
            }
        };
        send(&nostr, emoji, picture);
    });
}

/// The composer's text send to a DM. True when it went or is held in order;
/// false keeps the draft.
#[allow(clippy::too_many_arguments)]
pub(crate) fn send_text_dm(
    mut state: Store<AppState>,
    settings: Store<ClientSettings>,
    nostr: &NostrTx,
    secret: secp256k1::SecretKey,
    channel_id: Id,
    peer: String,
    content: String,
    reply_event: Option<String>,
) -> bool {
    let preview = preview_emoji(&state.peek(), channel_id, &content);
    let Some(emoji) = preview else {
        state.write().error_toast =
            Some("Custom emoji unavailable. Your draft has been kept.".into());
        return false;
    };
    let needs_upload = settings.peek().emoji_blob_server.is_some()
        && emoji.iter().any(|(_, url)| url.starts_with("data:"));
    let queue = dm_send_queue(channel_id);
    if !needs_upload {
        if !emoji.is_empty() && !emoji_fit(&content, &emoji) {
            state.write().error_toast = Some(
                "Custom emoji too large. Enable emoji uploads or remove it from the message."
                    .into(),
            );
            return false;
        }
        if let Ok(_turn) = queue.try_lock() {
            return send_dm(state, nostr, peer, content, reply_event, emoji);
        }
    }
    // Shown now with the clock; anything typed meanwhile queues behind
    // it, since restamping it later would read as a skewed clock (trap 18).
    let key = uuid::Uuid::new_v4().to_string();
    if !nostr.try_send(NostrCmd::Hold {
        key: key.clone(),
        peer: peer.clone(),
        text: content.clone(),
        reply_to: reply_event.clone(),
        emoji: emoji.clone(),
    }) {
        state.write().error_toast =
            Some("The message service is unavailable. Your draft has been kept.".into());
        return false;
    }
    let draft = crate::nostr::outbox::Draft {
        peer,
        text: content,
        reply_to: reply_event,
        emoji,
    };
    submit_held_dm(state, settings, nostr.clone(), secret, key, draft);
    true
}

pub(crate) fn submit_held_dm(
    mut state: Store<AppState>,
    settings: Store<ClientSettings>,
    nostr: NostrTx,
    secret: secp256k1::SecretKey,
    key: String,
    mut draft: crate::nostr::outbox::Draft,
) {
    let queue = dm_send_queue(crate::nostr::service::conversation_id(&draft.peer));
    crate::service_task::spawn_forever(async move {
        let _turn = queue.lock().await;
        let server = settings.peek().emoji_blob_server.clone();
        for (code, data) in &mut draft.emoji {
            if !data.starts_with("data:") {
                continue;
            }
            // A previous queued message may already have uploaded this exact picture.
            let saved = {
                let s = state.peek();
                s.saved_emoji
                    .iter()
                    .find(|e| e.shortcode == *code && s.emoji_images.get(&e.image) == Some(&*data))
                    .cloned()
            };
            if let Some(url) = saved.as_ref().and_then(|e| e.blossom_url.clone()) {
                *data = url;
                continue;
            }
            let Some(server) = &server else { continue };
            let now = chrono::Utc::now().timestamp();
            if let Ok(url) = crate::nostr::blossom::upload(server, &secret, data, now).await {
                if let Some(saved) = saved
                    && let Some(e) = state
                        .write()
                        .saved_emoji
                        .iter_mut()
                        .find(|e| e.image == saved.image)
                {
                    e.blossom_url = Some(url.clone());
                }
                *data = url;
            }
        }
        nostr.send(held_command(key, draft));
    });
}

fn emoji_fit(text: &str, emoji: &[(String, String)]) -> bool {
    let (_, skipped) = crate::emoji::dm_emoji_tags(text, |code| {
        emoji
            .iter()
            .find(|(name, _)| name == code)
            .map(|(_, url)| url.clone())
    });
    skipped.is_empty()
}

fn held_command(key: String, draft: crate::nostr::outbox::Draft) -> NostrCmd {
    if !emoji_fit(&draft.text, &draft.emoji) {
        return NostrCmd::EmojiUploadFailed { key };
    }
    NostrCmd::Send {
        peer: draft.peer,
        text: draft.text,
        reply_to: draft.reply_to,
        emoji: draft.emoji,
        replaces: Some(key),
    }
}

/// A GIF goes on its own, behind whatever this conversation is still sending.
pub(crate) fn send_gif_dm(
    state: Store<AppState>,
    nostr: &NostrTx,
    channel_id: Id,
    peer: String,
    url: String,
    reply_event: Option<String>,
) {
    let queue = dm_send_queue(channel_id);
    let nostr = nostr.clone();
    crate::service_task::spawn_forever(async move {
        let _turn = queue.lock().await;
        send_dm(state, &nostr, peer, url, reply_event, Vec::new());
    });
}

pub(crate) fn dm_edit(s: &AppState, channel_id: Id, message_id: Id, text: String) -> NostrCmd {
    let emoji = dm_emoji_tags(s, channel_id, &text).0;
    NostrCmd::Edit {
        channel_id,
        message_id,
        text,
        emoji,
    }
}

/// Everyone `@` may complete to here, each once, as `(pubkey, username)`:
/// the guild's members, or a DM's two people.
pub(crate) fn mention_candidates(s: &AppState, channel: Id) -> Vec<(String, String)> {
    let mut candidates = Vec::new();
    if let Some(peer) = s.dm_of(channel) {
        if let Some(me) = &s.self_user {
            candidates.push((me.pubkey.clone(), me.username.clone()));
        }
        let username = s
            .members
            .iter()
            .find(|m| m.user.pubkey == peer.other_pubkey)
            .map(|m| m.user.username.clone())
            .unwrap_or_else(|| s.display_name(&peer.other_pubkey));
        candidates.push((peer.other_pubkey.clone(), username));
    } else if let Some(ch) = s.channels.iter().find(|ch| ch.id == channel) {
        if s.can(ch.guild_id, crate::protocol::Permission::MentionEveryone) {
            candidates.push(("everyone".into(), "everyone".into()));
        }
        candidates.extend(
            s.members
                .iter()
                .filter(|m| m.guild_id == ch.guild_id)
                .map(|m| (m.user.pubkey.clone(), m.user.username.clone())),
        );
    }
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|(pubkey, _)| seen.insert(pubkey.clone()));
    candidates
}

/// A file for a guild channel, as the composer's File item reads it: `(name, data URL)`.
pub(crate) fn read_file(
    path: &std::path::Path,
    max_bytes: usize,
) -> Result<(String, String), String> {
    use base64::Engine as _;
    use std::io::Read;
    let mut bytes = Vec::new();
    gromi_rt::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(max_bytes.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return Err(format!(
            "Choose a nonempty file up to {} KB.",
            max_bytes / 1000
        ));
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid file name")?
        .to_owned();
    Ok((
        name,
        format!(
            "data:application/octet-stream;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ),
    ))
}

pub(crate) fn upload_limit(state: &AppState, channel_id: Id) -> usize {
    if state.dm_of(channel_id).is_some() {
        return crate::chat_image::MAX_DM_BYTES;
    }
    state
        .file_policy()
        .max_bytes
        .min(crate::protocol::MAX_GUILD_UPLOAD_BYTES as u64) as usize
}

pub(crate) const IMAGE_NOT_QUEUED: &str = "Could not queue the image. Your draft was kept.";
pub(crate) const NO_UPLOAD_CONFIRMATION: &str =
    "No upload confirmation. Check the chat before sending again.";
/// How long a file send waits for the server's word before saying so.
pub(crate) const FILE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

/// Most attachments one send takes. Each goes as its own message, the text with the first:
/// a guild message and a NIP-17 file event both carry one.
pub(crate) const MAX_ATTACHMENTS: usize = 10;
pub(crate) const TOO_MANY_ATTACHMENTS: &str = "Up to 10 attachments at a time.";

/// How many of `picked` fit beside the `held` ones, and whether some were left out.
pub(crate) fn room_for(held: usize, picked: usize) -> (usize, bool) {
    let room = MAX_ATTACHMENTS.saturating_sub(held);
    (picked.min(room), picked > room)
}

fn dm_uploads(s: &AppState) -> usize {
    s.dm_images
        .values()
        .filter(|image| matches!(image.status(), crate::nostr::dm_image::Status::Uploading))
        .count()
}

/// A batch's next DM picture waits, two minutes at most, while uploads already going take
/// every job slot: the service refuses a picture past `MAX_JOBS` rather than queueing it.
pub(crate) async fn dm_upload_room(state: Store<AppState>) {
    let deadline = gromi_rt::time::Instant::now() + std::time::Duration::from_secs(120);
    while dm_uploads(&state.peek()) >= crate::nostr::dm_image::MAX_JOBS
        && gromi_rt::time::Instant::now() < deadline
    {
        gromi_rt::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// The server's word on the file sent as `request_id`, or `NO_UPLOAD_CONFIRMATION` after
/// `FILE_PATIENCE`.
pub(crate) async fn file_confirmed(state: Store<AppState>, request_id: Id) -> Result<(), String> {
    let deadline = gromi_rt::time::Instant::now() + FILE_PATIENCE;
    loop {
        let answer = state
            .peek()
            .file_upload_result
            .clone()
            .filter(|(id, _)| *id == request_id);
        if let Some((_, why)) = answer {
            return why.map_or(Ok(()), Err);
        }
        if gromi_rt::time::Instant::now() >= deadline {
            return Err(NO_UPLOAD_CONFIRMATION.into());
        }
        gromi_rt::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// A DM picture goes to the person's file server, encrypted, through the Nostr
/// service; the receiver says whether it reached the outbox.
#[allow(clippy::too_many_arguments)]
pub(crate) fn queue_dm_image(
    settings: &ClientSettings,
    nostr: &NostrTx,
    peer: String,
    data_url: String,
    file_name: Option<String>,
    text: String,
    emoji: Vec<(String, String)>,
    reply_to: Option<String>,
    view_once: bool,
) -> Result<tokio::sync::oneshot::Receiver<Result<(), String>>, String> {
    let Some(server) = settings.dm_blob_server.clone() else {
        return Err(
            "Choose a file server in your account settings to send encrypted images.".into(),
        );
    };
    let permit = crate::nostr::dm_image::prepare_permit()?;
    let (queued, completion) = tokio::sync::oneshot::channel();
    if !nostr.try_send(NostrCmd::Image {
        peer,
        server,
        data_url,
        file_name,
        text,
        emoji,
        reply_to,
        view_once,
        queued,
        permit,
    }) {
        return Err("The message service is unavailable. Your draft has been kept.".into());
    }
    Ok(completion)
}

/// A guild picture's bounded preview, made off the async threads.
pub(crate) async fn image_preview(image: String) -> Option<String> {
    gromi_rt::task::spawn_blocking(move || {
        crate::chat_image::preview_data_url(&image).ok().flatten()
    })
    .await
    .ok()
    .flatten()
}

/// A guild picture as the server takes it: what is sent first, the id its answer
/// carries, and the original to send once the preview was taken.
pub(crate) fn guild_image(
    progressive: bool,
    channel_id: Id,
    content: String,
    image: String,
    preview: Option<String>,
    image_name: Option<String>,
    reply_to: Option<Id>,
) -> GuildImage {
    let request_id = Id::new_v4();
    match preview {
        Some(preview) if progressive => GuildImage {
            request_id,
            first: ClientMessage::BeginImageUpload {
                upload_id: request_id,
                channel_id,
                content,
                preview,
                bytes: image
                    .split_once(";base64,")
                    .map_or(0, |(_, b64)| (b64.len() / 4 * 3) as u64),
                image_name,
                reply_to,
            },
            original: Some(ClientMessage::CompleteImageUpload {
                upload_id: request_id,
                image,
            }),
        },
        image_preview => GuildImage {
            request_id,
            first: ClientMessage::SendMessage {
                image_name,
                channel_id,
                content,
                image: Some(image),
                image_preview,
                reply_to,
                request_id: Some(request_id),
            },
            original: None,
        },
    }
}

pub(crate) struct GuildImage {
    pub(crate) request_id: Id,
    pub(crate) first: ClientMessage,
    pub(crate) original: Option<ClientMessage>,
}

/// Sends a picture, waiting for the server to take it, so a refusal leaves the
/// draft where it was. The original follows on its own: its row is already shown.
#[cfg(feature = "ui")]
pub(crate) async fn send_guild_image(
    state: Store<AppState>,
    gateway: &crate::state::GatewayTx,
    picture: GuildImage,
) -> Result<(), String> {
    gateway.send(picture.first);
    file_confirmed(state, picture.request_id).await?;
    if let Some(original) = picture.original {
        gateway.send(original);
    }
    Ok(())
}

/// A picked GIF goes on its own, leaving the draft where it is.
pub(crate) fn send_gif(
    state: Store<AppState>,
    gateway: &crate::state::GatewayTx,
    nostr: &NostrTx,
    channel_id: Id,
    url: String,
    reply_to: Option<Id>,
) -> Result<(), &'static str> {
    let dm_peer = state
        .read()
        .dm_of(channel_id)
        .map(|d| d.other_pubkey.clone());
    if let Some(peer) = dm_peer {
        let reply_event = reply_to.and_then(|id| state.read().nostr_event_ids.get(&id).cloned());
        send_gif_dm(state, nostr, channel_id, peer, url, reply_event);
        return Ok(());
    }
    if state.peek().status != crate::state::ConnectionStatus::Ready {
        return Err("The server is reconnecting. Try the GIF again.");
    }
    gateway.send(ClientMessage::SendMessage {
        image_name: None,
        channel_id,
        content: url,
        image: None,
        image_preview: None,
        reply_to,
        request_id: None,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_saved_emoji_blocks_only_messages_using_it() {
        let mut state = AppState::empty();
        let channel = Id::new_v4();
        state.dms.push(crate::state::DmInfo {
            channel_id: channel,
            other_pubkey: "ab".repeat(32),
        });
        state.saved_emoji.push(crate::settings::SavedEmoji {
            shortcode: "cat".into(),
            image: "cat.png".into(),
            guild_id: Id::new_v4(),
            guild_name: String::new(),
            blossom_url: None,
        });
        assert_eq!(preview_emoji(&state, channel, ":unknown:"), Some(vec![]));
        assert_eq!(preview_emoji(&state, channel, ":cat:"), None);
        let url = "https://example.com/cat.png";
        state.saved_emoji[0].blossom_url = Some(url.into());
        assert_eq!(
            preview_emoji(&state, channel, ":cat: :cat:"),
            Some(vec![("cat".into(), url.into())])
        );
    }

    #[test]
    fn held_emoji_are_sent_inline_only_when_the_whole_message_fits() {
        let mut draft = crate::nostr::outbox::Draft {
            peer: "peer".into(),
            text: "hi :cat:".into(),
            reply_to: Some("original".into()),
            emoji: vec![("cat".into(), "data:image/png;base64,AA==".into())],
        };
        assert!(
            matches!(held_command("pending".into(), draft.clone()), NostrCmd::Send { emoji, .. } if emoji == draft.emoji)
        );
        draft.emoji[0]
            .1
            .push_str(&"a".repeat(crate::emoji::DM_INLINE_MAX));
        assert!(
            matches!(held_command("pending".into(), draft.clone()), NostrCmd::EmojiUploadFailed { key } if key == "pending")
        );
        draft.emoji[0].1 = "https://example.com/cat.png".into();
        assert!(
            matches!(held_command("pending".into(), draft), NostrCmd::Send { replaces: Some(key), reply_to: Some(reply), .. } if key == "pending" && reply == "original")
        );
    }

    #[test]
    fn a_send_takes_ten_attachments_and_says_when_some_were_left_out() {
        assert_eq!(room_for(0, 3), (3, false));
        assert_eq!(room_for(8, 3), (2, true));
        assert_eq!(room_for(10, 1), (0, true));
        assert_eq!(room_for(0, 10), (10, false));
    }

    fn custom(code: &str) -> GuildEmoji {
        GuildEmoji {
            id: uuid::Uuid::new_v4(),
            guild_id: uuid::Uuid::new_v4(),
            shortcode: code.into(),
            image: format!("{code}.png"),
            added_by: String::new(),
            created_ms: 0,
        }
    }

    #[test]
    fn quick_reactions_are_the_latest_usable_then_the_defaults() {
        let url = |e: &GuildEmoji| format!("blob:{}", e.shortcode);
        let recent = [
            "🚀".to_string(),
            ":lp:".to_string(),
            ":elsewhere:".to_string(),
            QUICK_REACTIONS[1].to_string(),
        ];
        assert_eq!(
            quick_reactions(&recent, &[custom("lp")], url),
            [
                ("🚀".to_string(), String::new()),
                (":lp:".to_string(), "blob:lp".to_string()),
                (QUICK_REACTIONS[1].to_string(), String::new()),
                (QUICK_REACTIONS[0].to_string(), String::new()),
            ]
        );
        // A DM reacts in unicode only, so its pictures fall to the defaults.
        let dm = quick_reactions(&recent, &[], url);
        assert_eq!(dm.len(), 4);
        assert!(
            dm.iter()
                .all(|(e, image)| !e.starts_with(':') && image.is_empty())
        );
    }
}
