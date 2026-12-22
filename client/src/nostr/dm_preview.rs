//! Short-lived hints never enter history, notifications or the durable outbox.
//! The normal image rumor remains the only authoritative message.

use super::{
    delivery::{Routes, Senders},
    dm_image::{self, Descriptor, Image, Job},
    event, nip17, nip59,
};
use crate::{protocol::Id, state::AppState};
use serde::{Deserialize, Serialize};

pub(super) const CAPABILITY: &str = "gromi:dm-preview:1";
pub(super) const KIND: u16 = 24136;
const TTL: i64 = 180;

impl Incoming {
    pub(crate) fn label(&self) -> &'static str {
        match self.phase {
            Phase::Uploading => "The sender is uploading the original…",
            Phase::Failed | Phase::Cancelled => "The sender could not upload the original.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Phase {
    Uploading,
    Failed,
    Cancelled,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Incoming {
    pub phase: Phase,
    pub until: i64,
    sent: i64,
}

#[derive(Serialize, Deserialize)]
struct Hint {
    original: String,
    preview: Descriptor,
    phase: Phase,
    sent: i64,
}

fn id(channel: Id, original: &str, preview: &str) -> Id {
    nip17::message_id(&format!("{CAPABILITY}/{channel}/{original}/{preview}"))
}

fn hint(job: &Job, phase: Phase, sent: i64) -> Option<Hint> {
    let preview = job.image.preview.as_deref()?;
    if job.image.is_file() || job.image.view_once || preview.url.is_empty() {
        return None;
    }
    Some(Hint {
        original: job.image.hash.clone(),
        preview: preview.clone(),
        phase,
        sent,
    })
}

pub(super) fn publish(
    job: &Job,
    phase: Phase,
    secret: &secp256k1::SecretKey,
    routes: &Routes,
    senders: &mut Senders,
) {
    if !cfg!(feature = "dm-preview-pilot") || !routes.supports_previews(&job.peer) {
        return;
    }
    let sent = chrono::Utc::now().timestamp_millis();
    let at = sent / 1000;
    let Some(body) = hint(job, phase, sent) else {
        return;
    };
    let Ok(content) = serde_json::to_string(&body) else {
        return;
    };
    let rumor = event::rumor(
        &event::xonly_hex(secret),
        at,
        KIND,
        vec![vec!["p".into(), job.peer.clone()]],
        content,
    );
    let Ok(wrap) = nip59::wrap_with_expiration(secret, &job.peer, &rumor, at, Some(at + TTL))
    else {
        return;
    };
    let delivery = senders.publish_transient(wrap, routes.targets(&job.peer, &[]), at + TTL);
    crate::service_task::spawn(async move {
        let _ = delivery.await;
    });
}

pub(super) fn receive(s: &mut AppState, r: &event::Rumor, owner: &str, now: i64) {
    let channel = nip17::conversation_id(&r.pubkey);
    if r.kind != KIND
        || r.tag("p") != Some(owner)
        || r.pubkey == owner
        || r.content.len() > 8192
        || r.created_at <= now.saturating_sub(TTL)
        || r.created_at > now.saturating_add(30)
        || s.selected_channel != Some(channel)
        || s.mutes.contains(&r.pubkey)
        || !crate::dm_image_view::allowed(s, channel)
    {
        return;
    }
    let Ok(Hint {
        original,
        preview,
        phase,
        sent,
    }) = serde_json::from_str(&r.content)
    else {
        return;
    };
    if sent / 1000 != r.created_at
        || !dm_image::valid_hash(&original)
        || preview.view_once
        || preview.preview.is_some()
        || !matches!(preview.mime.as_str(), "image/jpeg" | "image/png")
        || preview.url.is_empty()
        || !(17..=gromi_image_policy::MAX_OUTPUT_BYTES + 16).contains(&preview.size)
        || preview.validate().is_err()
    {
        return;
    }
    let key = id(channel, &original, &preview.hash);
    if s.dm_images
        .values()
        .any(|i| i.channel_id == channel && i.descriptor.hash == original)
    {
        return;
    }
    if let Some(old) = s.dm_images.get(&key) {
        let Some(info) = &old.incoming else { return };
        if info.phase == Phase::Cancelled
            || info.sent > sent
            || (info.sent == sent && (phase == Phase::Uploading || info.phase == phase))
        {
            return;
        }
    } else if s
        .dm_images
        .values()
        .filter(|i| i.incoming.is_some())
        .count()
        >= 4
    {
        return;
    }
    let entry = s
        .dm_images
        .entry(key)
        .or_insert_with(|| Image::received(channel, preview));
    entry.incoming = Some(Incoming {
        phase,
        until: r.created_at.saturating_add(TTL),
        sent,
    });
    if phase == Phase::Cancelled {
        entry.unload();
        if s.image_viewer
            .as_ref()
            .is_some_and(|v| v.pending == Some(key))
        {
            s.image_viewer = None
        }
    }
}

pub(crate) fn visible(s: &AppState, channel: Id) -> Vec<Id> {
    if !crate::dm_image_view::allowed(s, channel) {
        return vec![];
    }
    let mut rows: Vec<_> = s
        .dm_images
        .iter()
        .filter_map(|(key, image)| {
            let info = image.incoming.as_ref()?;
            (image.channel_id == channel && info.phase != Phase::Cancelled)
                .then_some((info.sent, *key))
        })
        .collect();
    rows.sort_unstable();
    rows.into_iter().map(|(_, key)| key).collect()
}

pub(super) fn expire(s: &mut AppState, now: i64) {
    s.dm_images.retain(|_, i| {
        i.incoming
            .as_ref()
            .is_none_or(|p| p.until > now && Some(i.channel_id) == s.selected_channel)
    });
    if let Some(key) = s.image_viewer.as_ref().and_then(|v| v.pending)
        && !s.dm_images.contains_key(&key)
    {
        s.image_viewer = None
    }
}

pub(super) fn finish(s: &mut AppState, channel: Id, descriptor: &Descriptor, final_id: Id) {
    let Some(preview) = descriptor.preview.as_deref() else {
        return;
    };
    let key = id(channel, &descriptor.hash, &preview.hash);
    if !s
        .dm_images
        .get(&key)
        .is_some_and(|img| img.incoming.is_some())
    {
        return;
    }
    s.dm_images.remove(&key);
    #[cfg(feature = "ffi")]
    if let Some(image) = s.dm_images.get_mut(&final_id) {
        image.replaces_preview = Some(key);
    }
    #[cfg(not(feature = "ffi"))]
    let _ = final_id;
    if let Some(view) = s.image_viewer.as_mut().filter(|v| v.pending == Some(key))
        && let Some(me) = &s.self_user
    {
        view.pending = None;
        view.target = Some(crate::features::image_view::Original::Dm {
            owner: me.pubkey.clone(),
            descriptor: Box::new(descriptor.clone()),
        });
        view.retry();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

    #[test]
    fn the_wrapped_hint_excludes_the_original_key_and_caption() {
        let sender = secp256k1::SecretKey::from_slice(&[1; 32]).unwrap();
        let receiver = secp256k1::SecretKey::from_slice(&[2; 32]).unwrap();
        let mut job = Job {
            id: "job".into(),
            peer: event::xonly_hex(&receiver),
            text: "private caption".into(),
            emoji: vec![],
            reply_to: None,
            server: "https://example.com".into(),
            created_at: 100,
            image: dm_image::encrypt(PNG).unwrap().0,
        };
        assert!(hint(&job, Phase::Uploading, 100000).is_none());
        let mut preview = dm_image::encrypt(PNG).unwrap().0;
        preview.url = "https://example.com/preview.png".into();
        job.image.preview = Some(Box::new(preview));
        let body = hint(&job, Phase::Uploading, 100000).unwrap();
        let content = serde_json::to_string(&body).unwrap();
        let original = serde_json::to_value(&job.image).unwrap();
        assert!(!content.contains(original["key"].as_str().unwrap()));
        assert!(!content.contains(&job.text));
        let rumor = event::rumor(
            &event::xonly_hex(&sender),
            100,
            KIND,
            vec![vec!["p".into(), job.peer.clone()]],
            content,
        );
        let wrap =
            nip59::wrap_with_expiration(&sender, &job.peer, &rumor, 100, Some(100 + TTL)).unwrap();
        let received = nip59::unwrap(&receiver, &wrap).unwrap();
        assert_eq!(received.pubkey, rumor.pubkey);
        assert_eq!(received.content, rumor.content);
        job.image.view_once = true;
        assert!(hint(&job, Phase::Uploading, 100000).is_none());
    }

    #[test]
    fn only_the_latest_inbox_can_opt_in() {
        let secret = secp256k1::SecretKey::from_slice(&[1; 32]).unwrap();
        let mut routes = Routes::default();
        let event = nip17::dm_relay_list(&secret, &[], 10);
        routes.note(&event);
        assert_eq!(
            routes.supports_previews(&event.pubkey),
            cfg!(feature = "dm-preview-pilot")
        );
        routes.note(&event::sign_with(
            &secret,
            11,
            nip17::KIND_DM_RELAYS,
            vec![],
            String::new(),
        ));
        routes.note(&event);
        assert!(!routes.supports_previews(&event.pubkey));
    }

    #[test]
    fn accepted_live_previews_respect_replay_expiry_and_final_delivery() {
        let peer = "ab".repeat(32);
        let owner = "cd".repeat(32);
        let channel = nip17::conversation_id(&peer);
        let mut s = AppState::empty();
        s.self_user = Some(crate::protocol::User {
            pubkey: owner.clone(),
            username: "me".into(),
        });
        s.dms.push(crate::state::DmInfo {
            channel_id: channel,
            other_pubkey: peer.clone(),
        });
        s.selected_channel = Some(channel);
        let mut image = dm_image::encrypt(PNG).unwrap().0;
        let mut preview = dm_image::encrypt(PNG).unwrap().0;
        preview.url = "https://example.com/preview.png".into();
        image.preview = Some(Box::new(preview.clone()));
        let signal = |phase, sent| {
            event::rumor(
                &peer,
                sent / 1000,
                KIND,
                vec![vec!["p".into(), owner.clone()]],
                serde_json::to_string(&Hint {
                    original: image.hash.clone(),
                    preview: preview.clone(),
                    phase,
                    sent,
                })
                .unwrap(),
            )
        };
        let start = signal(Phase::Uploading, 100000);
        receive(&mut s, &start, &owner, 100);
        assert!(s.dm_images.is_empty());
        s.accept_dm(&peer);
        receive(&mut s, &start, &owner, 100 + TTL);
        receive(&mut s, &start, &peer, 100);
        assert!(s.dm_images.is_empty());
        receive(&mut s, &start, &owner, 100);
        let key = visible(&s, channel)[0];
        receive(&mut s, &signal(Phase::Failed, 100001), &owner, 100);
        receive(&mut s, &start, &owner, 100);
        assert!(s.dm_images[&key].incoming.as_ref().unwrap().phase == Phase::Failed);
        receive(&mut s, &signal(Phase::Uploading, 101000), &owner, 101);
        assert!(s.dm_images[&key].incoming.as_ref().unwrap().phase == Phase::Uploading);
        receive(&mut s, &signal(Phase::Cancelled, 102000), &owner, 102);
        receive(&mut s, &start, &owner, 102);
        assert!(visible(&s, channel).is_empty());
        expire(&mut s, 102 + TTL);
        assert!(s.dm_images.is_empty());
        receive(&mut s, &signal(Phase::Uploading, 300000), &owner, 300);
        let mut view =
            crate::features::image_view::ImageView::new(std::sync::Arc::new(PNG.into()), None);
        view.pending = Some(key);
        let viewer = view.id;
        s.image_viewer = Some(view);
        let mid = nip17::message_id("final");
        let mut final_image = image.clone();
        final_image.url = "https://example.com/full.png".into();
        s.dm_images
            .insert(mid, Image::received(channel, final_image.clone()));
        finish(&mut s, channel, &final_image, mid);
        assert!(
            s.image_viewer
                .as_ref()
                .is_some_and(|v| v.id == viewer && v.pending.is_none() && v.target.is_some())
        );
        s.image_viewer = None;
        receive(&mut s, &signal(Phase::Uploading, 300000), &owner, 300);
        finish(&mut s, channel, &final_image, mid);
        assert!(visible(&s, channel).is_empty() && s.image_viewer.is_none());
    }
}
