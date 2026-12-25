//! A full server: what is refused, what makes room, what is never touched, and
//! what the operator gets back.

use base64::Engine as _;
use gromi_server::media::MediaStore;
use gromi_server::protocol::{
    CleanupScope, ClientMessage, Id, Message, STORAGE_FULL, ServerMessage, ServerSettings,
    StorageLevel, User, WhenFull,
};
use gromi_server::state::{AppState, BeginImageUploadInput, ImageMessageInput};
use gromi_server::store::Store;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const KB: usize = 1000;
const DAY_MS: i64 = 86_400_000;

struct Fixture {
    state: AppState,
    owner: User,
    guild: Id,
    channel: Id,
}

async fn fixture(when_full: WhenFull) -> Fixture {
    let dir = std::env::temp_dir().join(format!("gromi-storage-{}", Id::new_v4()));
    let store = Store::open_in(&dir).await.unwrap();
    let media = MediaStore::open(dir.join("media"), u64::MAX).unwrap();
    let state = AppState::load_or_seed(store, media, Default::default())
        .await
        .unwrap();
    let owner = User {
        pubkey: "11".repeat(32),
        username: "owner".into(),
    };
    let (guild, channels, _, _) = state.create_guild("test", None, &owner).await.unwrap();
    let channel = channels
        .iter()
        .find(|c| c.kind == gromi_server::protocol::ChannelKind::Text)
        .unwrap()
        .id;
    let f = Fixture {
        state,
        owner,
        guild: guild.id,
        channel,
    };
    f.settings(|s| s.when_full = when_full).await;
    f
}

/// A valid picture of about `bytes`, different for each `seed`.
fn picture(seed: u8, bytes: usize) -> String {
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut data = b64.decode(PNG).unwrap();
    data.resize(data.len().max(bytes), seed);
    format!("data:image/png;base64,{}", b64.encode(data))
}

impl Fixture {
    async fn settings(&self, edit: impl FnOnce(&mut ServerSettings)) {
        let mut settings = gromi_server::server_settings::effective(&self.state);
        edit(&mut settings);
        self.state
            .store
            .set_server_settings(&serde_json::to_string(&settings).unwrap())
            .await
            .unwrap();
        gromi_server::server_settings::load(&self.state, Default::default())
            .await
            .unwrap();
    }

    async fn post(&self, seed: u8, bytes: usize) -> Result<Message, String> {
        self.state
            .push_image_message(ImageMessageInput {
                channel_id: self.channel,
                author: self.owner.clone(),
                content: format!("picture {seed}"),
                image: Some(picture(seed, bytes)),
                image_preview: None,
                image_name: Some("p.png".into()),
                reply_to: None,
            })
            .await
    }

    async fn file(&self, bytes: usize) -> Result<Message, String> {
        self.state
            .handle_chat_tool(
                &self.owner,
                ClientMessage::SendFile {
                    request_id: Id::new_v4(),
                    channel_id: self.channel,
                    name: "notes.txt".into(),
                    data_url: format!(
                        "data:application/octet-stream;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(vec![7; bytes])
                    ),
                    content: "notes".into(),
                    reply_to: None,
                },
            )
            .await?;
        Ok(self.newest().await)
    }

    async fn pin(&self, message: Id, pinned: bool) {
        self.state
            .handle_chat_tool(
                &self.owner,
                ClientMessage::PinMessage {
                    channel_id: self.channel,
                    message_id: message,
                    pinned,
                },
            )
            .await
            .unwrap();
    }

    async fn history(&self) -> Vec<Message> {
        self.state
            .store
            .history(self.channel, 100, None, None)
            .await
            .unwrap()
    }

    async fn newest(&self) -> Message {
        self.history()
            .await
            .into_iter()
            .max_by_key(|m| m.created_at)
            .unwrap()
    }

    async fn message(&self, id: Id) -> Message {
        self.history()
            .await
            .into_iter()
            .find(|m| m.id == id)
            .unwrap()
    }

    async fn age(&self, id: Id, days: i64) {
        let mut message = self.message(id).await;
        self.state
            .store
            .delete_message(self.channel, id)
            .await
            .unwrap();
        message.created_at -= chrono::Duration::days(days);
        self.state.store.insert_message(&message).await.unwrap();
    }
}

fn removed(message: &Message) -> bool {
    message.image.is_none() && message.image_metadata.as_ref().is_some_and(|m| m.removed)
}

#[tokio::test]
async fn a_full_server_refuses_chat_media_and_still_takes_avatars_and_text() {
    let f = fixture(WhenFull::Refuse).await;
    let first = f.post(1, 60 * KB).await.unwrap();
    f.state.media.set_max_bytes(100 * KB as u64);

    assert_eq!(f.post(2, 60 * KB).await.unwrap_err(), STORAGE_FULL);
    assert_eq!(f.file(60 * KB).await.unwrap_err(), STORAGE_FULL);
    let refused = f
        .state
        .begin_image_upload(BeginImageUploadInput {
            conn_id: 1,
            author: f.owner.clone(),
            upload_id: Id::new_v4(),
            channel_id: f.channel,
            content: String::new(),
            preview: format!("data:image/png;base64,{PNG}"),
            bytes: 60 * KB as u64,
            image_name: None,
            reply_to: None,
        })
        .await;
    assert_eq!(refused.unwrap_err(), STORAGE_FULL, "before anyone sees it");
    assert_eq!(f.history().await.len(), 1);

    let avatar = f
        .state
        .image_reference(&f.owner.pubkey, &picture(3, 60 * KB))
        .unwrap();
    assert!(f.state.media.existing(&avatar).is_some());
    assert!(!removed(&f.message(first.id).await), "nothing was deleted");
}

#[tokio::test]
async fn a_cap_lowered_far_below_what_is_held_still_leaves_the_reserve() {
    let f = fixture(WhenFull::Refuse).await;
    f.post(1, 90 * KB).await.unwrap();
    f.state.media.set_max_bytes(10);
    assert!(
        f.state
            .image_reference(&f.owner.pubkey, &picture(2, 50 * KB))
            .is_ok()
    );
}

#[tokio::test]
async fn deleting_the_oldest_makes_room_and_keeps_the_text_and_the_pins() {
    let f = fixture(WhenFull::DeleteOldest).await;
    let pinned = f.post(1, 40 * KB).await.unwrap();
    f.pin(pinned.id, true).await;
    let old = f.post(2, 40 * KB).await.unwrap();
    let recent = f.post(3, 40 * KB).await.unwrap();
    f.state.media.set_max_bytes(130 * KB as u64);

    let new = f.post(4, 40 * KB).await.unwrap();

    let old = f.message(old.id).await;
    assert!(removed(&old), "{old:?}");
    assert_eq!(old.content, "picture 2");
    assert_eq!(old.image_metadata.unwrap().name.as_deref(), Some("p.png"));
    for id in [pinned.id, recent.id, new.id] {
        let message = f.message(id).await;
        assert!(f.state.media.existing(&message.image.unwrap()).is_some());
    }
    assert!(f.state.media.kept_bytes() <= 130 * KB as u64);
}

#[tokio::test]
async fn an_upload_that_could_never_fit_deletes_nothing() {
    let f = fixture(WhenFull::DeleteOldest).await;
    let kept = f.post(1, 40 * KB).await.unwrap();
    f.state.media.set_max_bytes(50 * KB as u64);
    assert_eq!(f.post(2, 80 * KB).await.unwrap_err(), STORAGE_FULL);
    assert!(!removed(&f.message(kept.id).await));
}

#[tokio::test]
async fn freeing_by_age_gives_back_what_the_preview_said() {
    let f = fixture(WhenFull::Refuse).await;
    let old = f.post(1, 40 * KB).await.unwrap();
    let old_file = f.file(30 * KB).await.unwrap();
    let recent = f.post(2, 40 * KB).await.unwrap();
    f.age(old.id, 40).await;
    // Past the file's own expiry it would already be gone, so it is only just old enough.
    f.settings(|s| s.limits.max_file_retention_days = 90).await;
    f.state.apply_expiry().await.unwrap();
    f.age(old_file.id, 40).await;
    let before = f.state.media.kept_bytes();

    let scope = CleanupScope {
        image_days: Some(30),
        file_days: Some(30),
    };
    let expected = f.state.cleanup_preview(scope).await.unwrap();
    assert_eq!((expected.images, expected.files), (1, 1));
    assert!(
        !removed(&f.message(old.id).await),
        "a preview deletes nothing"
    );

    let only_files = CleanupScope {
        image_days: None,
        ..scope
    };
    let files = f.state.free_storage(only_files).await.unwrap();
    assert_eq!((files.images, files.files), (0, 1));
    let pictures = f.state.free_storage(scope).await.unwrap();
    assert_eq!((pictures.images, pictures.files), (1, 0));
    assert_eq!(
        (pictures.image_bytes, files.file_bytes),
        (expected.image_bytes, expected.file_bytes)
    );
    assert_eq!(
        before - f.state.media.kept_bytes(),
        expected.image_bytes + expected.file_bytes
    );
    assert!(removed(&f.message(old.id).await));
    assert!(!removed(&f.message(recent.id).await));
    let file = f.message(old_file.id).await.attachment.unwrap();
    assert!(file.expires_ms.unwrap() <= chrono::Utc::now().timestamp_millis());
}

#[tokio::test]
async fn a_new_expiry_reaches_what_is_already_stored_and_skips_the_pins() {
    let f = fixture(WhenFull::Refuse).await;
    let old = f.post(1, KB).await.unwrap();
    let pinned = f.post(2, KB).await.unwrap();
    f.pin(pinned.id, true).await;
    let file = f.file(KB).await.unwrap();
    let pinned_file = f.file(2 * KB).await.unwrap();
    f.pin(pinned_file.id, true).await;
    assert_eq!(
        f.message(pinned_file.id)
            .await
            .attachment
            .unwrap()
            .expires_ms,
        None
    );
    for id in [old.id, pinned.id, file.id, pinned_file.id] {
        f.age(id, 5).await;
    }

    f.settings(|s| {
        s.limits.max_file_retention_days = 30;
        s.limits.max_image_retention_days = Some(10);
    })
    .await;
    f.state.apply_expiry().await.unwrap();
    let kept = f.message(file.id).await;
    assert_eq!(
        kept.attachment.unwrap().expires_ms,
        Some(kept.created_at.timestamp_millis() + 30 * DAY_MS),
        "a longer expiry moves the date of a file that is still there"
    );
    assert!(!removed(&f.message(old.id).await));

    f.settings(|s| {
        s.limits.max_file_retention_days = 3;
        s.limits.max_image_retention_days = Some(3);
    })
    .await;
    f.state.apply_expiry().await.unwrap();
    assert!(removed(&f.message(old.id).await));
    assert!(!removed(&f.message(pinned.id).await));
    let gone = f.message(file.id).await.attachment.unwrap();
    assert!(f.state.media.existing(&gone.media).is_none());
    let held = f.message(pinned_file.id).await.attachment.unwrap();
    assert!(f.state.media.existing(&held.media).is_some());
    assert_eq!(held.expires_ms, None);
}

#[tokio::test]
async fn usage_says_what_the_space_went_to() {
    let f = fixture(WhenFull::Refuse).await;
    f.post(1, 40 * KB).await.unwrap();
    f.file(30 * KB).await.unwrap();
    f.state
        .handle_chat_tool(
            &f.owner,
            ClientMessage::CreateGuildSticker {
                guild_id: f.guild,
                name: "wave".into(),
                image: picture(9, 20 * KB),
            },
        )
        .await
        .unwrap();
    let usage = f.state.storage_usage().await;
    assert_eq!(usage.images, 40 * KB as u64);
    assert_eq!(usage.files, 30 * KB as u64);
    assert_eq!(usage.emojis, 20 * KB as u64);
    assert_eq!(usage.total(), f.state.media.kept_bytes());
}

#[tokio::test]
async fn the_operator_is_warned_at_eighty_percent_unless_room_is_made_by_itself() {
    let f = fixture(WhenFull::Refuse).await;
    f.post(1, 85 * KB).await.unwrap();
    let level = |f: &Fixture| match f.state.storage_status() {
        ServerMessage::StorageStatus { level, .. } => level,
        other => panic!("{other:?}"),
    };
    f.state.media.set_max_bytes(200 * KB as u64);
    assert_eq!(level(&f), StorageLevel::Ok);
    f.state.media.set_max_bytes(100 * KB as u64);
    assert_eq!(level(&f), StorageLevel::Near);
    f.state.media.set_max_bytes(85 * KB as u64);
    assert_eq!(level(&f), StorageLevel::Full);
    f.settings(|s| s.when_full = WhenFull::DeleteOldest).await;
    f.state.media.set_max_bytes(85 * KB as u64);
    assert_eq!(level(&f), StorageLevel::Ok);
}
