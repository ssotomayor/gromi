//! Server Settings: only an operator reads or changes them, every member hears
//! the name and the ceilings, the ceilings hold guilds to them, and what the
//! launch configuration set wins over the dialog.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use gromi_bot::{Bot, BotIdentity};
use gromi_server::livekit::LiveKitConfig;
use gromi_server::protocol::{
    ChannelKind, CleanupScope, ClientMessage, GuildCreation, Id, ServerInfo, ServerMessage,
    ServerSettings, ServerSettingsView, StorageLevel,
};
use gromi_server::server_settings::LaunchSettings;

async fn next_timeout(session: &mut Bot) -> ServerMessage {
    tokio::time::timeout(Duration::from_secs(5), session.next_event())
        .await
        .expect("timed out waiting for a gateway event")
        .expect("connection closed unexpectedly")
}

fn temp_data_dir() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "gromi-server-settings-{}-{}-{n}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

async fn spawn_in(
    dir: PathBuf,
    operator: &BotIdentity,
    launch: LaunchSettings,
) -> (String, gromi_server::ServerHandle) {
    let preferred: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let cfg = gromi_server::ServerConfig {
        livekit: LiveKitConfig::from_env(&dir),
        operators: HashSet::from([operator.pubkey().to_string()]),
        identities: Default::default(),
        launch,
        data_dir: dir,
        admission: Default::default(),
    };
    let handle = gromi_server::spawn(preferred, 100, cfg)
        .await
        .expect("spawn");
    (format!("ws://{}", handle.addr), handle)
}

async fn arrive(url: &str, identity: &BotIdentity, name: &str) -> (Bot, ServerInfo, Vec<Id>) {
    let mut bot = Bot::connect_as_user(url, identity, name).await.unwrap();
    loop {
        if let ServerMessage::Ready { server, guilds, .. } = next_timeout(&mut bot).await {
            return (bot, server, guilds.iter().map(|g| g.id).collect());
        }
    }
}

async fn fetch(bot: &mut Bot) -> Result<ServerSettingsView, String> {
    bot.send(&ClientMessage::FetchServerSettings).await.unwrap();
    loop {
        match next_timeout(bot).await {
            ServerMessage::ServerSettings { view } => return Ok(view),
            ServerMessage::Error { message } => return Err(message),
            _ => continue,
        }
    }
}

async fn save(bot: &mut Bot, settings: ServerSettings) -> Result<ServerSettingsView, String> {
    bot.send(&ClientMessage::SetServerSettings {
        settings,
        free: false,
    })
    .await
    .unwrap();
    loop {
        match next_timeout(bot).await {
            ServerMessage::ServerSettings { view } => return Ok(view),
            ServerMessage::Error { message } => return Err(message),
            _ => continue,
        }
    }
}

async fn error_after(bot: &mut Bot, msg: ClientMessage) -> String {
    bot.send(&msg).await.unwrap();
    loop {
        if let ServerMessage::Error { message } = next_timeout(bot).await {
            return message;
        }
    }
}

fn tightened() -> ServerSettings {
    let mut settings = ServerSettings {
        name: Some("Ana's place".into()),
        ..ServerSettings::default()
    };
    settings.limits.max_upload_bytes = 100_000;
    settings.limits.max_message_retention_days = Some(30);
    settings.limits.guild_creation = GuildCreation::Operators;
    settings
}

#[tokio::test]
async fn only_an_operator_changes_them_and_every_member_hears() {
    let operator_id = BotIdentity::generate();
    let (url, _h) = spawn_in(temp_data_dir(), &operator_id, Default::default()).await;
    let (mut operator, info, _) = arrive(&url, &operator_id, "Op").await;
    assert_eq!(info, ServerInfo::default());
    let (mut member, _, _) = arrive(&url, &BotIdentity::generate(), "Member").await;

    assert!(fetch(&mut member).await.is_err());
    assert!(
        save(&mut member, tightened()).await.is_err(),
        "a member cannot change the server"
    );
    assert_eq!(
        fetch(&mut operator).await.unwrap().settings,
        ServerSettings::default()
    );

    let view = save(&mut operator, tightened()).await.unwrap();
    assert_eq!(view.settings, tightened());
    assert!(!view.pinned.name);

    let heard = loop {
        if let ServerMessage::ServerInfo(info) = next_timeout(&mut member).await {
            break info;
        }
    };
    assert_eq!(heard.name.as_deref(), Some("Ana's place"));
    assert_eq!(heard.limits.max_upload_bytes, 100_000);

    let refused = error_after(
        &mut member,
        ClientMessage::CreateGuild {
            name: "Mine".into(),
            template: None,
        },
    )
    .await;
    assert!(refused.contains("operator"), "{refused}");

    let invalid = ServerSettings {
        media_max_bytes: 1,
        ..tightened()
    };
    assert!(save(&mut operator, invalid).await.is_err());
}

#[tokio::test]
async fn the_launch_configuration_wins_and_the_dialog_keeps_the_rest() {
    let dir = temp_data_dir();
    let operator_id = BotIdentity::generate();
    let pinned = LaunchSettings {
        name: Some(Some("From env".into())),
        media_max_bytes: Some(64 << 20),
        ..LaunchSettings::default()
    };
    let (url, handle) = spawn_in(dir.clone(), &operator_id, pinned).await;
    let (mut operator, info, _) = arrive(&url, &operator_id, "Op").await;
    assert_eq!(info.name.as_deref(), Some("From env"));

    let view = save(&mut operator, tightened()).await.unwrap();
    assert!(view.pinned.name && view.pinned.media_max_bytes);
    assert_eq!(view.settings.name.as_deref(), Some("From env"));
    assert_eq!(view.settings.media_max_bytes, 64 << 20);
    assert_eq!(view.settings.limits, tightened().limits);
    drop(operator);
    handle.abort();
    tokio::time::sleep(Duration::from_millis(200)).await;

    let (url, _h) = spawn_in(dir, &operator_id, Default::default()).await;
    let (mut operator, info, _) = arrive(&url, &operator_id, "Op").await;
    assert_eq!(
        info.name, None,
        "a name typed while the variable pinned it was never the operator's to keep"
    );
    let view = fetch(&mut operator).await.unwrap();
    assert_eq!(view.settings.limits, tightened().limits);
    assert_eq!(
        view.settings.media_max_bytes,
        ServerSettings::default().media_max_bytes
    );
}

#[tokio::test]
async fn the_server_total_counts_every_guild_and_lifts_when_cleared() {
    let operator_id = BotIdentity::generate();
    let (url, _h) = spawn_in(temp_data_dir(), &operator_id, Default::default()).await;
    let (mut operator, _, existing) = arrive(&url, &operator_id, "Op").await;
    let (mut member, _, _) = arrive(&url, &BotIdentity::generate(), "Member").await;

    let mut capped = ServerSettings::default();
    capped.limits.max_guilds = Some(existing.len() as u32 + 1);
    save(&mut operator, capped.clone()).await.unwrap();

    let create = || ClientMessage::CreateGuild {
        name: "Mine".into(),
        template: None,
    };
    member.send(&create()).await.unwrap();
    loop {
        match next_timeout(&mut member).await {
            ServerMessage::GuildJoined { .. } => break,
            ServerMessage::Error { message } => panic!("refused under the cap: {message}"),
            _ => continue,
        }
    }
    let full = error_after(&mut operator, create()).await;
    assert!(full.contains("already holds"), "{full}");

    capped.limits.max_guilds = Some(0);
    assert!(save(&mut operator, capped).await.is_err());

    save(&mut operator, ServerSettings::default())
        .await
        .unwrap();
    operator.send(&create()).await.unwrap();
    loop {
        match next_timeout(&mut operator).await {
            ServerMessage::GuildJoined { .. } => break,
            ServerMessage::Error { message } => panic!("refused with no cap: {message}"),
            _ => continue,
        }
    }
}

async fn frame(bot: &mut Bot, wanted: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
    loop {
        let message = next_timeout(bot).await;
        if wanted(&message) {
            return message;
        }
    }
}

fn noise_file(seed: u64, bytes: usize) -> String {
    use base64::Engine as _;
    let data: Vec<u8> = (0..bytes as u64)
        .map(|i| (i.wrapping_mul(seed + 31) >> 3) as u8)
        .collect();
    format!(
        "data:application/octet-stream;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(data)
    )
}

#[tokio::test]
async fn only_the_operator_frees_space_and_everyone_sees_what_went() {
    let operator_id = BotIdentity::generate();
    let (url, _h) = spawn_in(temp_data_dir(), &operator_id, Default::default()).await;
    let (mut operator, _, _) = arrive(&url, &operator_id, "Op").await;
    let status = frame(&mut operator, |m| {
        matches!(m, ServerMessage::StorageStatus { .. })
    })
    .await;
    assert!(matches!(
        status,
        ServerMessage::StorageStatus {
            level: StorageLevel::Ok,
            ..
        }
    ));
    let mut member = Bot::connect_as_user(&url, &BotIdentity::generate(), "Member")
        .await
        .unwrap();
    let ready = frame(&mut member, |m| matches!(m, ServerMessage::Ready { .. })).await;
    let ServerMessage::Ready { channels, .. } = ready else {
        unreachable!()
    };
    let channel_id = channels
        .iter()
        .find(|c| c.kind == ChannelKind::Text && !c.read_only)
        .unwrap()
        .id;
    for seed in 0..3 {
        member
            .send(&ClientMessage::SendFile {
                request_id: Id::new_v4(),
                channel_id,
                name: "big.bin".into(),
                data_url: noise_file(seed, 7_000_000),
                content: String::new(),
                reply_to: None,
            })
            .await
            .unwrap();
        let sent = frame(&mut member, |m| {
            matches!(m, ServerMessage::FileUploadResult { .. })
        })
        .await;
        assert!(
            matches!(sent, ServerMessage::FileUploadResult { error: None, .. }),
            "{sent:?}"
        );
    }

    let scope = CleanupScope {
        image_days: Some(30),
        file_days: Some(30),
    };
    for command in [
        ClientMessage::PreviewStorageCleanup { scope },
        ClientMessage::FreeStorage { scope },
    ] {
        let refused = error_after(&mut member, command).await;
        assert!(refused.contains("operator"), "{refused}");
    }

    operator
        .send(&ClientMessage::PreviewStorageCleanup { scope })
        .await
        .unwrap();
    let answer = frame(&mut operator, |m| {
        matches!(m, ServerMessage::StorageCleanup { .. })
    })
    .await;
    assert!(
        matches!(answer, ServerMessage::StorageCleanup { totals, done: false, .. } if totals.files == 0)
    );

    let settings = ServerSettings {
        media_max_bytes: 16 << 20,
        ..ServerSettings::default()
    };
    operator
        .send(&ClientMessage::SetServerSettings {
            settings,
            free: true,
        })
        .await
        .unwrap();
    let ServerMessage::MediaRemoved { files, .. } = frame(&mut member, |m| {
        matches!(m, ServerMessage::MediaRemoved { .. })
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(files.len(), 1, "only as many as the new limit needs");
    let view = loop {
        if let ServerMessage::ServerSettings { view } = next_timeout(&mut operator).await
            && view.usage.files < 21_000_000
        {
            break view;
        }
    };
    assert_eq!(view.usage.files, 14_000_000);
}

#[tokio::test]
async fn a_refused_picture_does_not_cost_the_rest_of_a_profile() {
    let operator_id = BotIdentity::generate();
    let (url, _h) = spawn_in(temp_data_dir(), &operator_id, Default::default()).await;
    let (mut member, _, _) = arrive(&url, &BotIdentity::generate(), "Member").await;
    member
        .send(&ClientMessage::SetProfile {
            avatar: Some("https://example.com/me.png".into()),
            banner: None,
            bio: Some("still here".into()),
            status: None,
            custom_status: None,
            hide_guild_owner: false,
            hide_operator: false,
            updated_at: 5,
        })
        .await
        .unwrap();
    let ServerMessage::Error { message } =
        frame(&mut member, |m| matches!(m, ServerMessage::Error { .. })).await
    else {
        unreachable!()
    };
    assert!(message.starts_with("avatar:"), "{message}");
    let ServerMessage::ProfileUpdate(profile) = frame(&mut member, |m| {
        matches!(m, ServerMessage::ProfileUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(profile.bio.as_deref(), Some("still here"));
    assert_eq!(profile.avatar, None);
    assert_eq!(
        profile.updated_at, 0,
        "an older stamp, so the client offers the picture again"
    );
}
