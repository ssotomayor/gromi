//! Retention deletes on a timer and reports a count nobody reads, so the wrong
//! side of the cutoff is the one worth pinning down.

use std::path::PathBuf;

use gromi_server::protocol::{Channel, ChannelKind, Guild, GuildVisibility, Id, Message, User};
use gromi_server::store::Store;

fn temp_db() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "gromi-retention-{}-{}-{n}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir.join("store.sqlite")
}

fn guild(name: &str) -> Guild {
    Guild {
        id: Id::new_v4(),
        name: name.into(),
        icon: None,
        owner_pubkey: "00".repeat(32),
        accent: None,
        visibility: GuildVisibility::Public,
        description: None,
        icon_image: None,
        banner: None,
        join_gate: Default::default(),
        rules: None,
        panic_mode: false,
        leveling: Default::default(),
    }
}

fn channel(guild_id: Id) -> Channel {
    Channel {
        divider: Default::default(),
        id: Id::new_v4(),
        guild_id,
        name: "general".into(),
        kind: ChannelKind::Text,
        topic: None,
        read_only: false,
        user_limit: 0,
        slowmode_secs: 0,
        markdown: false,
        position: 0,
        access: None,
    }
}

fn message(channel_id: Id, at_ms: i64, body: &str) -> Message {
    Message {
        event_notice: None,
        level_up: None,
        poll: None,
        author_bot: false,
        edited_at: None,
        image_metadata: None,
        attachment: None,
        pinned: false,
        id: Id::new_v4(),
        channel_id,
        author: User {
            pubkey: "11".repeat(32),
            username: "alice".into(),
        },
        content: body.into(),
        image: None,
        reactions: Vec::new(),
        reply_to: None,
        created_at: chrono::DateTime::from_timestamp_millis(at_ms).expect("a real timestamp"),
    }
}

async fn contents(store: &Store, channel_id: Id) -> Vec<String> {
    let mut got: Vec<String> = store
        .history(channel_id, u32::MAX, None, None)
        .await
        .expect("history")
        .into_iter()
        .map(|m| m.content)
        .collect();
    got.sort();
    got
}

/// The cutoff is in milliseconds and the column is too. A unit mismatch here
/// deletes everything or nothing, and both look like a working sweep from the
/// outside: the count it returns goes to a log line.
#[tokio::test]
async fn the_sweep_takes_what_is_older_than_the_cutoff_and_nothing_else() {
    let store = Store::open(&temp_db()).await.expect("open");
    let g = guild("keep");
    store.upsert_guild(&g).await.expect("guild");
    let ch = channel(g.id);
    store.upsert_channel(&ch).await.expect("channel");

    let cutoff = 1_700_000_000_000i64;
    for (at, body) in [
        (cutoff - 1_000, "older"),
        (cutoff, "exactly at the cutoff"),
        (cutoff + 1_000, "newer"),
    ] {
        store
            .insert_message(&message(ch.id, at, body))
            .await
            .expect("insert");
    }

    let deleted = store.sweep_messages(cutoff).await.expect("sweep");

    assert_eq!(deleted, 1, "only the one strictly older should go");
    assert_eq!(
        contents(&store, ch.id).await,
        vec!["exactly at the cutoff".to_string(), "newer".to_string()],
        "the message on the cutoff is kept, so the boundary is not off by one"
    );
}

#[tokio::test]
async fn a_cutoff_before_everything_deletes_nothing() {
    let store = Store::open(&temp_db()).await.expect("open");
    let g = guild("young");
    store.upsert_guild(&g).await.expect("guild");
    let ch = channel(g.id);
    store.upsert_channel(&ch).await.expect("channel");
    store
        .insert_message(&message(ch.id, 1_700_000_000_000, "recent"))
        .await
        .expect("insert");

    let deleted = store.sweep_messages(0).await.expect("sweep");

    assert_eq!(deleted, 0);
    assert_eq!(contents(&store, ch.id).await, vec!["recent".to_string()]);
}
