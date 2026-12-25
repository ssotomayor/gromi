//! Server Settings (`ServerSettingsDialog`, operator only): Identity, Storage and
//! limits, Guilds and Apps, each refused for anyone else as the dialog is hidden
//! from them (the server re-checks every command, trap 5).

use super::*;
use crate::protocol::{
    AppsPolicy as Policy, CleanupScope, LaunchSource, ServerSettingsView, StorageLevel as Level,
};
use crate::server_settings_form::{self as form, Form, UnlistedDefault};

/// `protocol::AppsPolicy`: which apps a guild admin may install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AppsPolicy {
    /// Guild admins install any app.
    Open,
    /// Only apps the operator approves.
    Approved,
    /// No apps.
    Off,
}

/// The dialog's fields, numbers kept as typed so a half-written one does not jump.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerSettingsForm {
    pub name: String,
    pub description: String,
    pub listed_public: bool,
    /// Latitude and longitude, both or neither.
    pub lat: String,
    pub lon: String,
    /// Media storage cap, MB.
    pub media_mb: String,
    /// Chat files, avatars and banners, emojis and stickers: KB each.
    pub upload_kb: String,
    pub avatar_kb: String,
    pub sticker_kb: String,
    /// File expiry, days.
    pub file_days: String,
    /// Chat pictures, days; blank keeps them as long as their message.
    pub image_days: String,
    /// Message history, days; blank keeps it forever.
    pub message_days: String,
    /// A full server deletes the oldest chat pictures and files instead of refusing new ones.
    pub delete_oldest: bool,
    /// Guilds per person.
    pub max_guilds: String,
    /// Guilds on this server; blank is no limit.
    pub max_total_guilds: String,
    /// Only operators create guilds.
    pub operators_only: bool,
}

/// How full the server is, as its owner is warned (`protocol::StorageLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StorageLevel {
    Ok,
    Near,
    Full,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StoragePart {
    /// "Chat pictures", in the app's language.
    pub label: String,
    pub size: String,
    /// Of the bar, 0 to 1.
    pub share: f32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StorageOverview {
    /// "469.3 MB" and "2 GB".
    pub used: String,
    pub limit: String,
    pub percent: u32,
    pub level: StorageLevel,
    pub parts: Vec<StoragePart>,
}

/// What deleting would free, and what stays in use after.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CleanupOutcome {
    pub freed: String,
    pub left: String,
}

/// The answer to `preview_storage_cleanup`, or what `free_storage` did once `done`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StorageCleanup {
    pub image_days: Option<u32>,
    pub file_days: Option<u32>,
    pub images: u32,
    pub files: u32,
    pub image_size: String,
    pub file_size: String,
    pub only_images: CleanupOutcome,
    pub only_files: CleanupOutcome,
    pub both: CleanupOutcome,
    pub done: bool,
}

/// A new limit under what is stored.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StorageOver {
    pub limit: String,
    /// "Free {0} now".
    pub frees: String,
    /// The server makes room by itself: nothing to choose.
    pub always_frees: bool,
}

/// What Save would delete, asked first.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerSettingsAsk {
    pub title: String,
    pub help: String,
    /// Messages older than this many days.
    pub history_days: Option<u32>,
    /// Pictures and files older than these: `preview_storage_cleanup` counts them.
    pub image_days: Option<u32>,
    pub file_days: Option<u32>,
    pub over: Option<StorageOver>,
}

/// Fields the launch configuration set: shown, not editable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ServerSettingPins {
    pub name: bool,
    pub description: bool,
    pub listed_public: bool,
    pub location: bool,
    pub media_max_bytes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerAppRow {
    pub guild_name: String,
    pub bot_pubkey: String,
    pub name: String,
    /// Its manifest says it is an AI agent: the "AI" mark (trap 39: shown, never trusted).
    pub agent: bool,
}

/// The Apps tab; `None` until the server answers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerAppsTab {
    pub policy: AppsPolicy,
    /// Keys (hex) the operator approved, under `Approved`.
    pub approved: Vec<String>,
    pub banned: Vec<String>,
    /// Every guild's installs on this server.
    pub installs: Vec<ServerAppRow>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ServerSettingsSnapshot {
    /// The saved values as the form starts; `None` until the server answers.
    pub form: Option<ServerSettingsForm>,
    pub pinned: ServerSettingPins,
    /// Under a pinned field, where to change it.
    pub pin_hint: String,
    /// Registers on a rendezvous: otherwise the name only labels the server list.
    pub publishes: bool,
    pub media_min_mb: u64,
    /// `None` until the server answers.
    pub storage: Option<StorageOverview>,
    pub cleanup: Option<StorageCleanup>,
    /// Guilds: the default guild newcomers land in, `None` for the system guilds.
    pub default_guild: Option<String>,
    /// The public guilds the picker lists.
    pub default_choices: Vec<GuildChoice>,
    /// The default when the picker does not list it: its label.
    pub unlisted_default: Option<String>,
    /// That default is private: "newcomers join no guild".
    pub private_default: bool,
    pub apps: Option<ServerAppsTab>,
}

/// What Save would do with the form as it stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerSettingsChanges {
    pub dirty: bool,
    /// Save deletes something: it asks this first.
    pub ask: Option<ServerSettingsAsk>,
}

#[uniffi::export]
impl Core {
    /// As the dialog opening: the settings and the Apps tab are asked for.
    pub async fn open_server_settings(&self) -> Answer<()> {
        self.run(|inner| async move {
            let gateway = operator_gateway(&inner)?;
            gateway.send(ClientMessage::FetchServerSettings);
            gateway.send(ClientMessage::FetchServerApps);
            Ok(())
        })
        .await
    }

    pub async fn server_settings(&self) -> Answer<ServerSettingsSnapshot> {
        self.run(|inner| async move {
            operator_gateway(&inner)?;
            Ok(snapshot(&inner.state()?.read()))
        })
        .await
    }

    pub async fn server_settings_changes(
        &self,
        form: ServerSettingsForm,
    ) -> Answer<ServerSettingsChanges> {
        self.run(move |inner| async move {
            operator_gateway(&inner)?;
            let state = inner.state()?;
            let s = state.read();
            let view = s.server_settings.as_ref().ok_or(NOT_LOADED)?;
            let typed = form_of(form);
            Ok(ServerSettingsChanges {
                dirty: typed != Form::from(&view.settings),
                ask: match form::submit(&typed, view, None) {
                    Ok(form::Submit::Ask(ask)) => Some(ask_record(ask)),
                    _ => None,
                },
            })
        })
        .await
    }

    /// Save: one that deletes is refused until `confirmed`, as the dialog asks
    /// first; `free` also takes what is over a lower limit. Errors are the form's.
    pub async fn save_server_settings(
        &self,
        form: ServerSettingsForm,
        confirmed: bool,
        free: bool,
    ) -> Answer<()> {
        self.run(move |inner| async move {
            let gateway = operator_gateway(&inner)?;
            let view = inner.state()?.peek().server_settings.clone();
            let view = view.ok_or(NOT_LOADED)?;
            match form::submit(&form_of(form), &view, confirmed.then_some(free))? {
                form::Submit::Ask(_) => Err(DELETES.into()),
                form::Submit::Send(message) => {
                    gateway.send(*message);
                    Ok(())
                }
            }
        })
        .await
    }

    /// Counts what is older than the days given, `None` leaving that kind out;
    /// the answer is the snapshot's `cleanup`.
    pub async fn preview_storage_cleanup(
        &self,
        image_days: Option<u32>,
        file_days: Option<u32>,
    ) -> Answer<()> {
        self.run(move |inner| async move {
            let scope = CleanupScope {
                image_days,
                file_days,
            };
            let gateway = operator_gateway(&inner)?;
            inner.state()?.write().storage_cleanup = None;
            gateway.send(ClientMessage::PreviewStorageCleanup { scope });
            Ok(())
        })
        .await
    }

    /// Deletes them, in every guild; the snapshot's `cleanup` is `done` after.
    pub async fn free_storage(
        &self,
        image_days: Option<u32>,
        file_days: Option<u32>,
    ) -> Answer<()> {
        self.run(move |inner| async move {
            let scope = CleanupScope {
                image_days,
                file_days,
            };
            operator_gateway(&inner)?.send(ClientMessage::FreeStorage { scope });
            Ok(())
        })
        .await
    }

    pub async fn set_apps_policy(&self, policy: AppsPolicy) -> Answer<()> {
        self.run(move |inner| async move {
            operator_gateway(&inner)?.send(ClientMessage::SetAppsPolicy {
                policy: policy_of(policy),
            });
            Ok(())
        })
        .await
    }

    /// Approve (or remove) an app by npub or hex key.
    pub async fn set_app_approved(&self, key: String, approved: bool) -> Answer<()> {
        self.run(move |inner| async move {
            let gateway = operator_gateway(&inner)?;
            let pubkey = crate::identity::pubkey_from_input(&key)?;
            gateway.send(ClientMessage::SetAppApproved { pubkey, approved });
            Ok(())
        })
        .await
    }

    /// Ban (or lift the ban on) an app by npub or hex key.
    pub async fn set_app_banned(&self, key: String, banned: bool) -> Answer<()> {
        self.run(move |inner| async move {
            let gateway = operator_gateway(&inner)?;
            let pubkey = crate::identity::pubkey_from_input(&key)?;
            gateway.send(ClientMessage::SetAppBanned { pubkey, banned });
            Ok(())
        })
        .await
    }
}

const NOT_LOADED: &str = "The server has not sent its settings yet.";
const DELETES: &str = "That deletes what is already stored. Confirm to save.";

/// The dialog's own condition: an operator in a live session.
fn operator_gateway(inner: &Inner) -> Answer<GatewayTx> {
    if !form::shown(&inner.state()?.peek()) {
        return Err(super::agents::NOT_OPERATOR.into());
    }
    inner.gateway()
}

fn policy_record(p: Policy) -> AppsPolicy {
    match p {
        Policy::Open => AppsPolicy::Open,
        Policy::Approved => AppsPolicy::Approved,
        Policy::Off => AppsPolicy::Off,
    }
}

fn policy_of(p: AppsPolicy) -> Policy {
    match p {
        AppsPolicy::Open => Policy::Open,
        AppsPolicy::Approved => Policy::Approved,
        AppsPolicy::Off => Policy::Off,
    }
}

fn ask_record(ask: form::Ask) -> ServerSettingsAsk {
    let (title, help) = ask.words();
    ServerSettingsAsk {
        title,
        help,
        history_days: ask.history,
        image_days: ask.expiry.and_then(|e| e.image_days),
        file_days: ask.expiry.and_then(|e| e.file_days),
        over: ask.over.map(|o| StorageOver {
            limit: form::size(o.limit),
            frees: form::size(o.frees),
            always_frees: o.always_frees,
        }),
    }
}

fn overview(view: &ServerSettingsView) -> StorageOverview {
    let (used, limit) = (view.usage.total(), view.settings.media_max_bytes);
    StorageOverview {
        used: form::size(used),
        limit: form::size(limit),
        percent: u32::try_from(form::percent_used(view)).unwrap_or(u32::MAX),
        level: match form::storage_level(view) {
            Level::Ok => StorageLevel::Ok,
            Level::Near => StorageLevel::Near,
            Level::Full => StorageLevel::Full,
        },
        parts: form::storage_parts(&view.usage)
            .into_iter()
            .map(|(label, bytes)| StoragePart {
                label: crate::i18n::text(label, &[]),
                size: form::size(bytes),
                share: (form::share(bytes, limit.max(used)) / 100.0) as f32,
            })
            .collect(),
    }
}

fn cleanup_record(c: crate::state::StorageCleanup, used: u64) -> StorageCleanup {
    let outcome = |bytes: u64| CleanupOutcome {
        freed: form::size(bytes),
        left: form::size(used.saturating_sub(bytes)),
    };
    let t = c.totals;
    StorageCleanup {
        image_days: c.scope.image_days,
        file_days: c.scope.file_days,
        images: t.images,
        files: t.files,
        image_size: form::size(t.image_bytes),
        file_size: form::size(t.file_bytes),
        only_images: outcome(t.image_bytes),
        only_files: outcome(t.file_bytes),
        both: outcome(t.image_bytes + t.file_bytes),
        done: c.done,
    }
}

fn form_record(f: Form) -> ServerSettingsForm {
    ServerSettingsForm {
        name: f.name,
        description: f.description,
        listed_public: f.listed_public,
        lat: f.lat,
        lon: f.lon,
        media_mb: f.media_mb,
        upload_kb: f.upload_kb,
        avatar_kb: f.avatar_kb,
        sticker_kb: f.sticker_kb,
        file_days: f.file_days,
        image_days: f.image_days,
        message_days: f.message_days,
        delete_oldest: f.delete_oldest,
        max_guilds: f.max_guilds,
        max_total_guilds: f.max_total_guilds,
        operators_only: f.operators_only,
    }
}

fn form_of(f: ServerSettingsForm) -> Form {
    Form {
        name: f.name,
        description: f.description,
        listed_public: f.listed_public,
        lat: f.lat,
        lon: f.lon,
        media_mb: f.media_mb,
        upload_kb: f.upload_kb,
        avatar_kb: f.avatar_kb,
        sticker_kb: f.sticker_kb,
        file_days: f.file_days,
        image_days: f.image_days,
        message_days: f.message_days,
        delete_oldest: f.delete_oldest,
        max_guilds: f.max_guilds,
        max_total_guilds: f.max_total_guilds,
        operators_only: f.operators_only,
    }
}

pub(crate) fn snapshot(s: &AppState) -> ServerSettingsSnapshot {
    let view = s.server_settings.as_ref();
    let pinned = view.map(|v| v.pinned.clone()).unwrap_or_default();
    let unlisted = form::unlisted_default(&s.guilds, s.default_guild);
    ServerSettingsSnapshot {
        form: view.map(|v| form_record(Form::from(&v.settings))),
        pinned: ServerSettingPins {
            name: pinned.name,
            description: pinned.description,
            listed_public: pinned.listed_public,
            location: pinned.location,
            media_max_bytes: pinned.media_max_bytes,
        },
        pin_hint: form::pin_hint(view.map_or(LaunchSource::Config, |v| v.source)),
        publishes: view.is_some_and(|v| v.publishes),
        media_min_mb: crate::protocol::MIN_MEDIA_MAX_BYTES / form::MIB,
        storage: view.map(overview),
        cleanup: s
            .storage_cleanup
            .map(|c| cleanup_record(c, view.map_or(0, |v| v.usage.total()))),
        default_guild: s.default_guild.map(|g| g.to_string()),
        default_choices: form::public_guilds(s)
            .into_iter()
            .map(|(id, name)| GuildChoice {
                guild_id: id.to_string(),
                name,
                members: 0,
            })
            .collect(),
        private_default: matches!(unlisted, Some(UnlistedDefault::Private(_))),
        unlisted_default: unlisted.map(|u| u.label()),
        apps: s.server_apps.as_ref().map(|a| ServerAppsTab {
            policy: policy_record(a.policy),
            approved: a.approved.clone(),
            banned: a.banned.clone(),
            installs: a
                .installs
                .iter()
                .map(|i| ServerAppRow {
                    guild_name: i.guild_name.clone(),
                    bot_pubkey: i.install.bot_pubkey.clone(),
                    name: i.install.name.clone(),
                    agent: i.install.app.as_ref().is_some_and(|a| a.agent.is_some()),
                })
                .collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_waits_for_the_server_and_then_starts_the_form_from_it() {
        let mut s = AppState::empty();
        let empty = snapshot(&s);
        assert!(empty.form.is_none() && empty.apps.is_none());
        s.server_settings = Some(crate::protocol::ServerSettingsView {
            settings: crate::protocol::ServerSettings {
                name: Some("Club".into()),
                ..Default::default()
            },
            pinned: crate::protocol::ServerSettingPins {
                name: true,
                ..Default::default()
            },
            source: LaunchSource::SelfHost,
            publishes: true,
            usage: crate::protocol::StorageUsage {
                images: 3 * form::MIB,
                ..Default::default()
            },
        });
        let read = snapshot(&s);
        let f = read.form.unwrap();
        assert_eq!(f.name, "Club");
        assert!(read.pinned.name && read.publishes);
        let storage = read.storage.unwrap();
        assert_eq!(
            (storage.used.as_str(), storage.limit.as_str()),
            ("3 MB", "2 GB")
        );
        assert_eq!(storage.parts[0].size, "3 MB");
        assert!(read.pin_hint.contains("host from"));
        assert_eq!(
            form_of(f.clone()),
            Form::from(&s.server_settings.as_ref().unwrap().settings)
        );
        assert_eq!(policy_of(policy_record(Policy::Approved)), Policy::Approved);
    }

    #[test]
    fn an_install_whose_manifest_says_agent_is_marked() {
        let guild = Id::new_v4();
        let install = |key: &str, agent: Option<crate::protocol::AgentInfo>| {
            crate::protocol::ServerAppInstall {
                guild_name: "Club".into(),
                install: crate::protocol::BotInstall {
                    guild_id: guild,
                    bot_pubkey: key.into(),
                    name: key.into(),
                    permissions: vec![],
                    intents: vec![],
                    may_call: vec![],
                    app: Some(crate::protocol::AppManifest {
                        name: key.into(),
                        description: String::new(),
                        icon: String::new(),
                        version: 1,
                        permissions: vec![],
                        intents: vec![],
                        commands: vec![],
                        activity: None,
                        agent,
                    }),
                    pending: None,
                    look: Default::default(),
                    access: Default::default(),
                },
            }
        };
        let mut s = AppState::empty();
        s.server_apps = Some(crate::state::ServerApps {
            policy: Policy::Open,
            approved: vec![],
            banned: vec![],
            installs: vec![
                install("dice", None),
                install(
                    "helper",
                    Some(crate::protocol::AgentInfo {
                        provider: "Groq".into(),
                        model: "llama".into(),
                    }),
                ),
            ],
        });
        let rows = snapshot(&s).apps.unwrap().installs;
        assert_eq!(
            rows.iter()
                .map(|r| (r.name.as_str(), r.agent))
                .collect::<Vec<_>>(),
            [("dice", false), ("helper", true)]
        );
    }
}
