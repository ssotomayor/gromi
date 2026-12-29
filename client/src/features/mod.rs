#[cfg(feature = "ui")]
mod accent_palette;
#[cfg(feature = "ui")]
pub mod account;
#[cfg(feature = "ui")]
pub mod activities;
#[cfg(feature = "ui")]
pub mod add_server;
#[cfg(feature = "ui")]
#[cfg_attr(target_family = "wasm", path = "../browser/agents_ui.rs")]
pub mod agents;
#[cfg(feature = "ui")]
pub mod app_notices;
#[cfg(feature = "ui")]
pub mod appearance;
#[cfg(feature = "ui")]
mod bookmarks;
#[cfg(feature = "ui")]
pub mod bot_commands;
#[cfg(feature = "ui")]
pub mod camera;
#[cfg(feature = "ui")]
pub mod channel_access;
#[cfg(feature = "ui")]
pub mod channels;
#[cfg(feature = "ui")]
pub mod chat;
#[cfg(feature = "ui")]
mod chat_scroll;
#[cfg(feature = "ui")]
mod chat_tools;
#[cfg(feature = "ui")]
pub mod connect;
#[cfg(feature = "ui")]
mod connections;
#[cfg(feature = "ui")]
pub mod create_channel;
#[cfg(feature = "ui")]
mod date_picker;
#[cfg(feature = "ui")]
pub mod discord_import;
#[cfg(feature = "ui")]
mod dismiss;
#[cfg(feature = "ui")]
pub mod dm_call;
#[cfg_attr(target_family = "wasm", path = "../browser/dm_call_actor.rs")]
pub(crate) mod dm_call_actor;
pub(crate) mod dm_call_view;
#[cfg(feature = "ui")]
mod dm_images;
#[cfg(feature = "ui")]
pub(crate) mod dm_menu;
#[cfg(feature = "ui")]
mod dm_requests;
#[cfg(feature = "ui")]
#[cfg_attr(target_family = "wasm", path = "../browser/dm_transfer_ui.rs")]
mod dm_transfer;
#[cfg(feature = "ui")]
mod events;
#[cfg(feature = "ui")]
pub(crate) mod focus;
#[cfg(feature = "ui")]
pub(crate) mod form_kit;
#[cfg(feature = "ui")]
mod gif_picker;
#[cfg(feature = "ui")]
pub mod globe;
mod globe_geometry;
#[cfg(feature = "ui")]
pub mod google_backup;
#[cfg(feature = "ui")]
pub mod guild_emoji;
#[cfg(feature = "ui")]
mod guild_hub;
#[cfg(feature = "ui")]
pub mod guild_leveling;
#[cfg(feature = "ui")]
pub mod guild_moderation;
#[cfg(feature = "ui")]
pub mod guild_settings;
#[cfg(feature = "ui")]
pub mod guilds;
#[cfg(feature = "ui")]
pub mod home;
#[cfg(all(feature = "ui", feature = "selfhost"))]
mod host_connections;
#[cfg(feature = "ui")]
pub mod icons;
#[cfg(feature = "ui")]
pub mod identity_setup;
#[cfg(feature = "ui")]
mod image_attachment;
#[cfg(feature = "ui")]
pub mod image_editor;
pub(crate) mod image_view;
#[cfg(feature = "ui")]
pub(crate) mod image_viewer;
#[cfg(feature = "ui")]
pub mod integrations;
#[cfg(feature = "ui")]
mod invite;
#[cfg(all(windows, feature = "desktop"))]
pub(crate) mod lechear;
#[cfg(feature = "ui")]
pub mod leveling;
#[cfg(feature = "ui")]
pub mod markup;
pub(crate) mod markup_parse;
#[cfg(any(
    target_os = "android",
    target_os = "macos",
    target_os = "windows",
    test
))]
mod media_supervision;
#[cfg(feature = "ui")]
pub mod members;
#[cfg(feature = "ui")]
mod mobile_workspace;
#[cfg(test)]
mod native_teardown;
#[cfg(feature = "ui")]
pub mod owner_badge;
pub(crate) mod pending_notice;
#[cfg(feature = "ui")]
mod polls;
#[cfg(feature = "ui")]
pub mod profiles;
#[cfg(feature = "ui")]
pub(crate) mod push;
#[cfg(feature = "ui")]
pub mod roles;
pub(crate) mod screen_capture;
pub(crate) mod screen_stats;
#[cfg(feature = "ui")]
pub mod screenshare;
#[cfg(feature = "ui")]
pub mod server_apps;
#[cfg(feature = "ui")]
pub mod server_rail;
#[cfg(feature = "ui")]
pub mod server_settings;
#[cfg(feature = "ui")]
mod settings_audio;
#[cfg(feature = "ui")]
pub mod settings_dialog;
pub(crate) mod settings_mic_status;
#[cfg(feature = "ui")]
mod settings_microphone;
#[cfg(feature = "ui")]
pub mod shell;
#[cfg(feature = "ui")]
pub mod soundboard;
#[cfg(feature = "ui")]
pub mod sounds;
#[cfg(feature = "ui")]
pub mod stickers;
#[cfg(feature = "ui")]
mod stream_layout;
#[cfg(feature = "ui")]
#[cfg_attr(target_family = "wasm", path = "../browser/stream_viewer.rs")]
mod stream_viewer;
#[cfg(feature = "ui")]
pub mod tooltip;
#[cfg(feature = "ui")]
pub mod topology;
#[cfg(feature = "ui")]
#[cfg(test)]
mod ui_update_bench;
pub(crate) mod video_lifecycle;
#[cfg_attr(target_family = "wasm", path = "../browser/voice.rs")]
pub mod voice;
#[cfg(feature = "ui")]
mod voice_drag;
#[cfg(not(target_family = "wasm"))]
mod voice_drift;
#[cfg(not(target_family = "wasm"))]
mod voice_endpoints;
#[cfg(feature = "ui")]
mod voice_invite;
pub(crate) mod voice_invite_link;
pub(crate) use voice_invite_link::{
    INVITE_LIFETIME_SECS, VoiceInviteInfo, is_expired_message, message_expiry, parse_voice_invite,
    strip_voice_invite,
};
#[cfg(all(feature = "ui", target_family = "wasm"))]
#[path = "../browser/unlock.rs"]
pub mod unlock;
#[cfg(feature = "ui")]
pub mod voice_menu;
#[cfg(not(target_family = "wasm"))]
mod voice_playback_recovery;
#[cfg(not(target_family = "wasm"))]
mod voice_subscriptions;
#[cfg(not(target_family = "wasm"))]
mod voice_video_protection;
#[cfg(feature = "ui")]
pub mod workspace;
#[cfg(feature = "ui")]
pub(crate) mod workspace_layout;
#[cfg(feature = "ui")]
pub mod workspace_menus;
