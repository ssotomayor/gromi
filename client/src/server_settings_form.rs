//! Server Settings' form (`features::server_settings`): the fields as typed, what
//! Save sends, and the default-guild picker's choices. Operator only.

use crate::protocol::rendezvous::GeoPoint;
use crate::protocol::{
    CleanupScope, ClientMessage, GuildCreation, GuildVisibility, Id, LaunchSource, ServerLimits,
    ServerSettings, ServerSettingsView, StorageLevel, StorageUsage, WhenFull,
};
use crate::state::{AppState, ServerSession, StorageStatus};

pub(crate) const MIB: u64 = 1024 * 1024;

/// The dialog is shown, and its commands sent, only to an operator in a live session.
pub(crate) fn shown(s: &AppState) -> bool {
    s.is_operator && s.server_session() == ServerSession::Live
}

/// Under a pinned field: where it can be changed instead.
pub(crate) fn pin_hint(source: LaunchSource) -> String {
    match source {
        LaunchSource::Config => crate::i18n::text(
            "Set in the server's configuration, which takes precedence.",
            &[],
        ),
        LaunchSource::SelfHost => crate::i18n::text(
            "Set in the form you host from; change it there next time you host.",
            &[],
        ),
    }
}

/// A number field emptied while its limit is on: refused, where blank would mean no limit.
pub(crate) const UNSET: &str = "-";
pub(crate) const MAX_MEDIA_MB: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_UPLOAD_MB: u64 = crate::protocol::MAX_GUILD_UPLOAD_BYTES as u64 / 1_000_000;

/// "Free up space": how old, in days, and its words.
pub(crate) const CLEANUP_AGES: [(u32, &str); 4] = [
    (30, "30 days"),
    (90, "90 days"),
    (180, "6 months"),
    (365, "1 year"),
];

/// What Save would delete, asked before it is sent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ask {
    /// Messages older than this many days.
    pub(crate) history: Option<u32>,
    /// Pictures and files past a shorter expiry; `PreviewStorageCleanup` counts them.
    pub(crate) expiry: Option<CleanupScope>,
    pub(crate) over: Option<Over>,
}

/// The new limit is under what is stored.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Over {
    pub(crate) limit: u64,
    pub(crate) used: u64,
    /// What a cleanup can take of the difference: pictures and files only.
    pub(crate) frees: u64,
    /// The server makes room by itself, so there is nothing to choose.
    pub(crate) always_frees: bool,
}

impl Ask {
    pub(crate) fn deletes(&self, free: bool) -> bool {
        self.history.is_some()
            || self.expiry.is_some()
            || self.over.as_ref().is_some_and(|o| free || o.always_frees)
    }

    /// The question's title and the line under it.
    pub(crate) fn words(&self) -> (String, String) {
        let Some(over) = &self.over else {
            return (
                crate::i18n::text("Delete what is already stored?", &[]),
                crate::i18n::text(
                    "The new limits apply to every guild, including what is already stored.",
                    &[],
                ),
            );
        };
        let help = if over.always_frees {
            crate::i18n::text(
                "This server is using {0}. The oldest chat pictures and files are deleted until it fits. This can't be undone.",
                &[size(over.used)],
            )
        } else {
            crate::i18n::text(
                "This server is using {0}, which is {1} over the new limit.",
                &[size(over.used), size(over.used - over.limit)],
            )
        };
        (
            crate::i18n::text("{0} is less than what's stored", &[size(over.limit)]),
            help,
        )
    }
}

pub(crate) enum Submit {
    /// Something is deleted for good: asked first.
    Ask(Ask),
    Send(Box<ClientMessage>),
}

/// Save: the form read, then what it deletes asked about, until `answer` says
/// whether to free what is over a lower limit.
pub(crate) fn submit(
    form: &Form,
    view: &ServerSettingsView,
    answer: Option<bool>,
) -> Result<Submit, String> {
    let next = form.parse()?;
    if let (Some(ask), None) = (ask(&next, view), answer) {
        return Ok(Submit::Ask(ask));
    }
    Ok(Submit::Send(Box::new(ClientMessage::SetServerSettings {
        settings: next,
        free: answer.unwrap_or(false),
    })))
}

fn ask(next: &ServerSettings, view: &ServerSettingsView) -> Option<Ask> {
    let (now, limits) = (&view.settings, &next.limits);
    let image_days = shortens(
        now.limits.max_image_retention_days,
        limits.max_image_retention_days,
    );
    let file_days = shortens(
        Some(now.limits.max_file_retention_days),
        Some(limits.max_file_retention_days),
    );
    let used = view.usage.total();
    let always_frees = next.when_full == WhenFull::DeleteOldest;
    let moved = next.media_max_bytes < now.media_max_bytes || next.when_full != now.when_full;
    let over = (moved
        && next.media_max_bytes < used
        && (always_frees || next.media_max_bytes < now.media_max_bytes))
        .then(|| Over {
            limit: next.media_max_bytes,
            used,
            frees: (used - next.media_max_bytes).min(view.usage.images + view.usage.files),
            always_frees,
        });
    let ask = Ask {
        history: shortens(
            now.limits.max_message_retention_days,
            limits.max_message_retention_days,
        ),
        expiry: (image_days.is_some() || file_days.is_some()).then_some(CleanupScope {
            image_days,
            file_days,
        }),
        over,
    };
    (ask.history.is_some() || ask.expiry.is_some() || ask.over.is_some()).then_some(ask)
}

pub(crate) fn storage_level(view: &ServerSettingsView) -> StorageLevel {
    let s = &view.settings;
    StorageLevel::of(view.usage.total(), s.media_max_bytes, s.when_full)
}

pub(crate) fn percent_used(view: &ServerSettingsView) -> u64 {
    view.usage.total().saturating_mul(100) / view.settings.media_max_bytes.max(1)
}

/// The space used by kind, in the order it is drawn, each with its English label.
pub(crate) fn storage_parts(u: &StorageUsage) -> [(&'static str, u64); 6] {
    [
        ("Chat pictures", u.images),
        ("Chat files", u.files),
        ("Avatars and banners", u.profiles),
        ("Emojis and sounds", u.emojis),
        ("Apps", u.apps),
        ("Everything else", u.other),
    ]
}

pub(crate) fn share(bytes: u64, of: u64) -> f64 {
    bytes as f64 * 100.0 / of.max(1) as f64
}

/// "469.3 MB", or "2 GB" from one up.
pub(crate) fn size(bytes: u64) -> String {
    let (value, unit) = if bytes >= 1024 * MIB {
        (bytes as f64 / (1024 * MIB) as f64, "GB")
    } else {
        (bytes as f64 / MIB as f64, "MB")
    };
    let text = format!("{value:.1}");
    format!("{} {unit}", text.strip_suffix(".0").unwrap_or(&text))
}

/// An upload size, kept in KB, as the whole MB its stepper shows.
pub(crate) fn upload_mb(kb: &str) -> u64 {
    let kb = kb.trim().parse::<u64>().unwrap_or_default();
    ((kb + 500) / 1000).clamp(1, MAX_UPLOAD_MB)
}

/// The same size exactly, when the stepper rounds it.
pub(crate) fn odd_size(kb: &str) -> Option<String> {
    let kb = kb.trim().parse::<u64>().ok()?;
    (kb % 1000 != 0).then(|| format!("{:.1}", kb as f64 / 1000.0))
}

/// What an operator is told as the server fills up: each step once, and on
/// arriving only that uploads are already being refused.
pub(crate) fn storage_warning(before: Option<StorageStatus>, now: StorageStatus) -> Option<String> {
    let seen = before.map_or(StorageLevel::Near, |b| b.level);
    if now.level <= seen {
        return None;
    }
    let percent = now.used_bytes.saturating_mul(100) / now.max_bytes.max(1);
    Some(match now.level {
        StorageLevel::Full => crate::i18n::text(
            "This server's storage is full, so new pictures and files are refused. Free up space in Server settings.",
            &[],
        ),
        _ => crate::i18n::text(
            "This server's storage is {0}% full. Free up space or raise the limit in Server settings.",
            &[percent.to_string()],
        ),
    })
}

/// The default-guild picker's list: the public guilds.
pub(crate) fn public_guilds(s: &AppState) -> Vec<(Id, String)> {
    s.guilds
        .iter()
        .filter(|g| g.visibility == GuildVisibility::Public)
        .map(|g| (g.id, g.name.clone()))
        .collect()
}

/// Numbers are kept as typed so a half-written one does not jump.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Form {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) listed_public: bool,
    pub(crate) lat: String,
    pub(crate) lon: String,
    pub(crate) media_mb: String,
    pub(crate) upload_kb: String,
    pub(crate) avatar_kb: String,
    pub(crate) sticker_kb: String,
    pub(crate) file_days: String,
    /// Chat pictures' expiry; blank keeps them as long as their message.
    pub(crate) image_days: String,
    pub(crate) message_days: String,
    pub(crate) delete_oldest: bool,
    pub(crate) max_guilds: String,
    pub(crate) max_total_guilds: String,
    pub(crate) operators_only: bool,
}

impl Form {
    pub(crate) fn from(s: &ServerSettings) -> Self {
        let l = &s.limits;
        Self {
            name: s.name.clone().unwrap_or_default(),
            description: s.description.clone().unwrap_or_default(),
            listed_public: s.listed_public,
            lat: s.location.map(|p| p.lat.to_string()).unwrap_or_default(),
            lon: s.location.map(|p| p.lon.to_string()).unwrap_or_default(),
            media_mb: (s.media_max_bytes / MIB).to_string(),
            upload_kb: (l.max_upload_bytes / 1000).to_string(),
            avatar_kb: (l.max_avatar_bytes / 1000).to_string(),
            sticker_kb: (l.max_sticker_bytes / 1000).to_string(),
            file_days: l.max_file_retention_days.to_string(),
            image_days: l
                .max_image_retention_days
                .map(|d| d.to_string())
                .unwrap_or_default(),
            delete_oldest: s.when_full == WhenFull::DeleteOldest,
            message_days: l
                .max_message_retention_days
                .map(|d| d.to_string())
                .unwrap_or_default(),
            max_guilds: l.max_guilds_per_owner.to_string(),
            max_total_guilds: l.max_guilds.map(|n| n.to_string()).unwrap_or_default(),
            operators_only: l.guild_creation == GuildCreation::Operators,
        }
    }

    /// The server validates again; this only catches what is not a number.
    pub(crate) fn parse(&self) -> Result<ServerSettings, String> {
        let number = |text: &str, what: &str| {
            text.trim()
                .parse::<u64>()
                .map_err(|_| crate::i18n::text("{0} must be a whole number.", &[what.to_string()]))
        };
        let blank = |text: &str| Some(text.trim().to_string()).filter(|t| !t.is_empty());
        let location = match (blank(&self.lat), blank(&self.lon)) {
            (None, None) => None,
            (Some(lat), Some(lon)) => Some(GeoPoint {
                lat: lat.parse().map_err(|_| bad_location())?,
                lon: lon.parse().map_err(|_| bad_location())?,
            }),
            _ => return Err(bad_location()),
        };
        let days = |text: &str, what: &str| match blank(text) {
            Some(days) => u32::try_from(number(&days, what)?)
                .map(Some)
                .map_err(|_| crate::i18n::text("Too many days.", &[])),
            None => Ok(None),
        };
        let message_days = days(&self.message_days, &crate::i18n::text("Messages", &[]))?;
        let image_days = days(&self.image_days, &crate::i18n::text("Chat pictures", &[]))?;
        let small = |text: &str, what: &str| {
            number(text, what).and_then(|n| {
                u32::try_from(n)
                    .map_err(|_| crate::i18n::text("{0} is too large.", &[what.to_string()]))
            })
        };
        let max_total_guilds = match blank(&self.max_total_guilds) {
            Some(n) => Some(small(&n, &crate::i18n::text("Guilds on this server", &[]))?),
            None => None,
        };
        Ok(ServerSettings {
            name: blank(&self.name),
            description: blank(&self.description),
            listed_public: self.listed_public,
            location,
            media_max_bytes: number(&self.media_mb, &crate::i18n::text("Storage limit", &[]))?
                .saturating_mul(MIB),
            when_full: if self.delete_oldest {
                WhenFull::DeleteOldest
            } else {
                WhenFull::Refuse
            },
            limits: ServerLimits {
                max_upload_bytes: number(
                    &self.upload_kb,
                    &crate::i18n::text("Chat pictures and files", &[]),
                )?
                .saturating_mul(1000),
                max_avatar_bytes: number(
                    &self.avatar_kb,
                    &crate::i18n::text("Guild icons, banners and event covers", &[]),
                )?
                .saturating_mul(1000),
                max_sticker_bytes: number(&self.sticker_kb, &crate::i18n::text("Stickers", &[]))?
                    .saturating_mul(1000),
                max_file_retention_days: small(
                    &self.file_days,
                    &crate::i18n::text("Chat files", &[]),
                )?,
                max_image_retention_days: image_days,
                max_message_retention_days: message_days,
                max_guilds_per_owner: small(
                    &self.max_guilds,
                    &crate::i18n::text("Guilds per person", &[]),
                )?,
                max_guilds: max_total_guilds,
                guild_creation: if self.operators_only {
                    GuildCreation::Operators
                } else {
                    GuildCreation::Anyone
                },
            },
        })
    }
}

fn bad_location() -> String {
    crate::i18n::text(
        "A location is a latitude and a longitude, or both left blank.",
        &[],
    )
}

/// The new number of days, when it deletes what the old one kept.
fn shortens(before: Option<u32>, after: Option<u32>) -> Option<u32> {
    match (before, after) {
        (_, None) => None,
        (None, Some(days)) => Some(days),
        (Some(old), Some(days)) => (days < old).then_some(days),
    }
}

/// The default when it is not one of the public guilds listed: a select whose value
/// matches no option shows its first, "The system guilds", which is where nobody lands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UnlistedDefault {
    Private(String),
    NotJoined,
}

impl UnlistedDefault {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Private(name) => crate::i18n::text(
                "{0} (private: newcomers land nowhere)",
                std::slice::from_ref(name),
            ),
            Self::NotJoined => crate::i18n::text("A guild you're not in", &[]),
        }
    }
}

pub(crate) fn unlisted_default(
    guilds: &[crate::protocol::Guild],
    current: Option<crate::protocol::Id>,
) -> Option<UnlistedDefault> {
    let id = current?;
    match guilds.iter().find(|g| g.id == id) {
        Some(g) if g.visibility == GuildVisibility::Public => None,
        Some(g) => Some(UnlistedDefault::Private(g.name.clone())),
        None => Some(UnlistedDefault::NotJoined),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_the_picker_does_not_list_is_still_shown() {
        let guild = |visibility| {
            let mut guild: crate::protocol::Guild = serde_json::from_value(serde_json::json!({
                "id": crate::protocol::Id::new_v4(), "name": "Lobby", "icon": null, "owner_pubkey": ""
            }))
            .unwrap();
            guild.visibility = visibility;
            guild
        };
        let public = guild(GuildVisibility::Public);
        let private = guild(GuildVisibility::Private);
        let listed = std::slice::from_ref(&public);
        assert_eq!(unlisted_default(listed, None), None);
        assert_eq!(unlisted_default(listed, Some(public.id)), None);
        assert_eq!(
            unlisted_default(std::slice::from_ref(&private), Some(private.id)),
            Some(UnlistedDefault::Private("Lobby".into()))
        );
        assert_eq!(
            unlisted_default(&[], Some(private.id)),
            Some(UnlistedDefault::NotJoined)
        );
    }

    #[test]
    fn an_operator_hears_of_each_step_once() {
        let at = |level| StorageStatus {
            level,
            used_bytes: 80,
            max_bytes: 100,
        };
        use StorageLevel::{Full, Near, Ok};
        let warned =
            |before: Option<StorageLevel>, now| storage_warning(before.map(at), at(now)).is_some();
        assert!(!warned(None, Ok) && !warned(None, Near) && warned(None, Full));
        assert!(warned(Some(Ok), Near) && warned(Some(Ok), Full) && warned(Some(Near), Full));
        assert!(!warned(Some(Full), Near) && !warned(Some(Near), Near) && !warned(Some(Near), Ok));
    }

    fn view(used: u64) -> ServerSettingsView {
        ServerSettingsView {
            settings: ServerSettings::default(),
            pinned: Default::default(),
            source: LaunchSource::Config,
            publishes: true,
            usage: StorageUsage {
                images: used,
                ..Default::default()
            },
        }
    }

    fn asks(view: &ServerSettingsView, change: impl FnOnce(&mut Form)) -> Option<Ask> {
        let mut form = Form::from(&view.settings);
        change(&mut form);
        match submit(&form, view, None).unwrap() {
            Submit::Ask(ask) => Some(ask),
            Submit::Send(_) => None,
        }
    }

    #[test]
    fn only_a_save_that_deletes_asks_first() {
        let v = view(100 * MIB);
        assert_eq!(asks(&v, |f| f.name = "New".into()), None);
        assert_eq!(asks(&v, |f| f.file_days = "365".into()), None);
        assert_eq!(asks(&v, |f| f.media_mb = "200".into()), None);
        assert_eq!(asks(&v, |f| f.delete_oldest = true), None);

        let history = asks(&v, |f| f.message_days = "30".into()).unwrap();
        assert_eq!((history.history, history.expiry), (Some(30), None));
        let expiry = asks(&v, |f| f.image_days = "90".into()).unwrap();
        assert_eq!(
            expiry.expiry,
            Some(CleanupScope {
                image_days: Some(90),
                file_days: None
            })
        );
        assert!(expiry.deletes(false) && expiry.over.is_none());
        assert_eq!(shortens(Some(10), Some(30)), None);
        assert_eq!(shortens(Some(10), None), None);
    }

    #[test]
    fn a_limit_under_what_is_stored_asks_whether_to_free_it() {
        let mut v = view(100 * MIB);
        let refuse = asks(&v, |f| f.media_mb = "60".into()).unwrap();
        let over = refuse.over.clone().unwrap();
        assert_eq!((over.frees, over.always_frees), (40 * MIB, false));
        assert!(refuse.deletes(true) && !refuse.deletes(false));

        let oldest = asks(&v, |f| {
            f.media_mb = "60".into();
            f.delete_oldest = true;
        });
        assert!(oldest.unwrap().deletes(false));

        v.usage.profiles = 50 * MIB;
        v.usage.images = 10 * MIB;
        let little = asks(&v, |f| f.media_mb = "20".into()).unwrap();
        assert_eq!(little.over.unwrap().frees, 10 * MIB);

        v.settings.media_max_bytes = 20 * MIB;
        assert_eq!(asks(&v, |f| f.name = "New".into()), None);
        assert_eq!(asks(&v, |f| f.media_mb = "40".into()), None);
        assert!(asks(&v, |f| f.delete_oldest = true).is_some());
    }

    #[test]
    fn the_answer_is_sent_with_the_save() {
        let v = view(100 * MIB);
        let mut form = Form::from(&v.settings);
        form.media_mb = "60".into();
        for free in [true, false] {
            let Ok(Submit::Send(message)) = submit(&form, &v, Some(free)) else {
                panic!("asked again");
            };
            assert!(
                matches!(*message, ClientMessage::SetServerSettings { free: f, .. } if f == free)
            );
        }
    }

    #[test]
    fn an_emptied_number_is_refused_rather_than_read_as_no_limit() {
        let v = view(0);
        let mut form = Form::from(&v.settings);
        form.image_days = UNSET.into();
        assert!(submit(&form, &v, None).is_err());
    }

    #[test]
    fn sizes_read_as_people_write_them() {
        assert_eq!(size(2048 * MIB), "2 GB");
        assert_eq!(size(256 * MIB), "256 MB");
        assert_eq!(size(MIB * 4693 / 10), "469.3 MB");
        assert_eq!(
            (upload_mb("2097"), odd_size("2097")),
            (2, Some("2.1".into()))
        );
        assert_eq!((upload_mb("10000"), odd_size("10000")), (10, None));
        assert_eq!(upload_mb("256"), 1);
    }

    #[test]
    fn a_form_reads_back_what_it_was_made_from() {
        let settings = ServerSettings {
            name: Some("Ana's".into()),
            location: Some(GeoPoint {
                lat: -34.6,
                lon: -58.4,
            }),
            media_max_bytes: 512 * MIB,
            ..ServerSettings::default()
        };
        assert_eq!(Form::from(&settings).parse().unwrap(), settings);
    }

    #[test]
    fn half_a_location_is_refused() {
        let mut form = Form::from(&ServerSettings::default());
        form.lat = "10".into();
        assert!(form.parse().is_err());
    }
}
