//! `GuildSettingsDialog`'s drafts and its one Save: what moved, and the messages
//! that say so. Roles, emoji and sounds save on their own buttons.

use crate::protocol::{
    ClientMessage, Guild, GuildVisibility, Id, JoinGate, Leveling, MemberSort, Permission,
    ServerLimits,
};
use crate::state::{AppState, GatewayTx};

pub(crate) const MAX_EMOJI_BYTES: usize = 256_000;
pub(crate) const NO_PICTURE: &str = "Pick an image first.";
pub(crate) const BAD_SHORTCODE: &str = "Name must be 2-32 characters of a-z, 0-9 or _.";
pub(crate) const EMOJI_TOO_LARGE: &str = "That image is over 256 KB.";
pub(crate) const NAME_MAX_CHARS: usize = 64;
pub(crate) const DESCRIPTION_MAX_CHARS: usize = 280;
pub(crate) const RULES_MAX_CHARS: usize = crate::protocol::MAX_RULES_CHARS;
#[cfg(any(feature = "ui", test))]
const LEVEL_TWO_XP: u64 = 10;
/// The Moderation tab's audit log shows the newest this many.
pub(crate) const AUDIT_SHOWN: usize = 50;

/// Every tab edits the same drafts, so one Save still covers them all; the dot
/// on a tab is how edits you can no longer see stay visible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuildTab {
    Overview,
    Access,
    Moderation,
    Leveling,
    Roles,
    Emoji,
    Soundboard,
}

/// The menu's groups, in order; a tab the member may not use is left out of its group.
#[cfg(any(feature = "ui", test))]
pub(crate) const MENU: [(&str, [Option<GuildTab>; 3]); 3] = [
    (
        "Guild",
        [
            Some(GuildTab::Overview),
            Some(GuildTab::Access),
            Some(GuildTab::Roles),
        ],
    ),
    (
        "Community",
        [Some(GuildTab::Moderation), Some(GuildTab::Leveling), None],
    ),
    (
        "Expression",
        [Some(GuildTab::Emoji), Some(GuildTab::Soundboard), None],
    ),
];

impl GuildTab {
    /// Nothing in these tabs is held for Save: each change is sent when it is made.
    #[cfg(any(feature = "ui", test))]
    pub(crate) fn applies_at_once(self) -> bool {
        matches!(
            self,
            GuildTab::Roles | GuildTab::Emoji | GuildTab::Soundboard
        )
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            GuildTab::Overview => "Overview",
            GuildTab::Access => "Access",
            GuildTab::Moderation => "Moderation",
            GuildTab::Leveling => "Leveling",
            GuildTab::Roles => "Roles",
            GuildTab::Emoji => "Emoji",
            GuildTab::Soundboard => "Soundboard",
        }
    }

    /// The desktop dialog's line under the title: its "Applies at once" chip says
    /// what Android's `heading` still has to spell out.
    #[cfg(any(feature = "ui", test))]
    pub(crate) fn blurb(self) -> &'static str {
        match self {
            GuildTab::Roles => "The order of roles and what each may do.",
            GuildTab::Emoji => "Custom emoji for this guild.",
            GuildTab::Soundboard => "Short sounds people in voice can play.",
            other => other.heading().1,
        }
    }

    pub(crate) fn heading(self) -> (&'static str, &'static str) {
        match self {
            GuildTab::Overview => (
                "Overview",
                "The name, description and pictures members see.",
            ),
            GuildTab::Access => ("Access", "Who can find this guild, and how people get in."),
            GuildTab::Moderation => (
                "Moderation",
                "How long messages are kept, who is banned, and what moderators did.",
            ),
            GuildTab::Leveling => (
                "Leveling",
                "What earns experience here, and what the ranks are called.",
            ),
            GuildTab::Roles => (
                "Roles",
                "The order of roles and what each may do. Everything here applies at once — not with Save changes.",
            ),
            GuildTab::Emoji => ("Emoji", "Custom emoji members type as :name:."),
            GuildTab::Soundboard => (
                "Soundboard",
                "Sounds anyone in a voice channel here can play to it.",
            ),
        }
    }
}

/// What this member may do here; the server checks each again (trap 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Abilities {
    pub manage: bool,
    pub roles: bool,
    pub emojis: bool,
    /// Uploading sounds is Manage guild: a sound is played into every call.
    pub sounds: bool,
    pub ban: bool,
    pub owner: bool,
    pub kick: bool,
}

pub(crate) fn abilities(s: &AppState, guild: Id) -> Abilities {
    let manage = s.can(guild, Permission::ManageGuild);
    Abilities {
        manage,
        roles: s.can(guild, Permission::ManageRoles),
        emojis: s.can(guild, Permission::ManageEmojis),
        sounds: manage,
        ban: s.can(guild, Permission::BanMembers),
        owner: s.is_owner(guild),
        kick: s.can(guild, Permission::KickMembers),
    }
}

/// Only the tabs this member may use: Manage roles alone opens the dialog on
/// its Roles tab, and must not be shown forms the server will refuse.
pub(crate) fn tabs(can: Abilities) -> Vec<GuildTab> {
    let mut tabs = Vec::new();
    if can.manage {
        tabs.extend([
            GuildTab::Overview,
            GuildTab::Access,
            GuildTab::Moderation,
            GuildTab::Leveling,
        ]);
    }
    if can.roles {
        tabs.push(GuildTab::Roles);
    }
    if can.emojis {
        tabs.push(GuildTab::Emoji);
    }
    if can.sounds {
        tabs.push(GuildTab::Soundboard);
    }
    tabs
}

/// `tabs` as the menu shows them: grouped, each group only with what is left in it.
#[cfg(any(feature = "ui", test))]
pub(crate) fn menu(allowed: &[GuildTab]) -> Vec<(&'static str, Vec<GuildTab>)> {
    MENU.iter()
        .map(|(group, tabs)| {
            let kept: Vec<_> = tabs
                .iter()
                .flatten()
                .copied()
                .filter(|t| allowed.contains(t))
                .collect();
            (*group, kept)
        })
        .filter(|(_, tabs)| !tabs.is_empty())
        .collect()
}

/// The dialog's opening: the invite code, the audit log, and the bans for whoever may lift them.
pub(crate) fn open(gateway: &GatewayTx, guild_id: Id, fetch_bans: bool) {
    crate::invites::request(gateway, guild_id);
    gateway.send(ClientMessage::FetchAuditLog { guild_id });
    if fetch_bans {
        gateway.send(ClientMessage::FetchBans {
            guild_id,
            after: None,
            limit: None,
        });
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Draft {
    pub name: String,
    pub description: String,
    /// A `media:` sentinel kept from the guild, or a data URL just picked.
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub private: bool,
    /// The retention field as typed; blank is none.
    pub retention: String,
    pub gate: JoinGate,
    pub rules: String,
    pub leveling: Leveling,
    pub panic_mode: bool,
}

impl Draft {
    pub(crate) fn of(g: &Guild, limits: &ServerLimits) -> Self {
        Self {
            name: g.name.clone(),
            description: g.description.clone().unwrap_or_default(),
            icon: g.icon_image.clone(),
            banner: g.banner.clone(),
            private: matches!(g.visibility, GuildVisibility::Private),
            // What applies, not what the guild once chose: a server limit below it wins.
            retention: limits
                .message_retention(g.retention_days)
                .map(|d| d.to_string())
                .unwrap_or_default(),
            gate: g.join_gate,
            rules: g.rules.clone().unwrap_or_default(),
            leveling: g.leveling.clone(),
            panic_mode: g.panic_mode,
        }
    }
}

/// What Save would write, field group by field group.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Changes {
    pub name_empty: bool,
    pub profile: bool,
    pub visibility: bool,
    pub retention: bool,
    pub gate: bool,
    pub panic: bool,
    pub leveling: bool,
    name: String,
    description: Option<String>,
    icon: Option<String>,
    banner: Option<String>,
    visibility_now: GuildVisibility,
    retention_now: Option<u32>,
    gate_now: JoinGate,
    rules_now: Option<String>,
    panic_now: bool,
    leveling_now: Leveling,
}

fn trimmed(text: &str) -> Option<String> {
    let t = text.trim().to_string();
    (!t.is_empty()).then_some(t)
}

pub(crate) fn changes(g: &Guild, limits: &ServerLimits, d: &Draft) -> Changes {
    let name = d.name.trim().to_string();
    let description = trimmed(&d.description);
    let rules_now = trimmed(&d.rules);
    let retention_now = d
        .retention
        .trim()
        .parse::<u32>()
        .ok()
        .map(|days| days.clamp(1, 3650));
    let visibility_now = if d.private {
        GuildVisibility::Private
    } else {
        GuildVisibility::Public
    };
    let name_changed = !name.is_empty() && name != g.name;
    // Compared through the same filter the server will apply, so re-ordering a
    // tier list into the order it already had does not read as an edit.
    let leveling_now = crate::protocol::sanitize_leveling(d.leveling.clone());
    // The member-list order is sent the moment it is picked (`sort_members`), so
    // it never counts as unsaved; Save still carries the draft's, the newest.
    let mut leveling_held = leveling_now.clone();
    leveling_held.member_sort = g.leveling.member_sort;
    Changes {
        name_empty: name.is_empty(),
        profile: name_changed
            || description != g.description
            || d.icon != g.icon_image
            || d.banner != g.banner,
        visibility: visibility_now != g.visibility,
        retention: retention_now != limits.message_retention(g.retention_days),
        gate: d.gate != g.join_gate || rules_now != g.rules,
        panic: d.panic_mode != g.panic_mode,
        leveling: leveling_held != g.leveling,
        name,
        description,
        icon: d.icon.clone(),
        banner: d.banner.clone(),
        visibility_now,
        retention_now,
        gate_now: d.gate,
        rules_now,
        panic_now: d.panic_mode,
        leveling_now,
    }
}

impl Changes {
    pub(crate) fn dirty(&self) -> bool {
        self.profile
            || self.visibility
            || self.retention
            || self.gate
            || self.panic
            || self.leveling
    }

    /// The dot on a tab: an edit there not saved yet.
    pub(crate) fn unsaved(&self, tab: GuildTab) -> bool {
        match tab {
            GuildTab::Overview => self.profile,
            GuildTab::Access => self.visibility || self.gate || self.panic,
            GuildTab::Moderation => self.retention,
            GuildTab::Leveling => self.leveling,
            GuildTab::Roles | GuildTab::Emoji | GuildTab::Soundboard => false,
        }
    }

    /// Save: only what moved, in this order; nothing without a name.
    pub(crate) fn messages(&self, guild_id: Id) -> Vec<ClientMessage> {
        if self.name_empty {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.profile {
            out.push(ClientMessage::SetGuildProfile {
                guild_id,
                name: Some(self.name.clone()),
                description: self.description.clone(),
                icon_image: self.icon.clone(),
                banner: self.banner.clone(),
            });
        }
        if self.visibility {
            out.push(ClientMessage::SetGuildVisibility {
                guild_id,
                visibility: self.visibility_now,
            });
        }
        if self.retention {
            out.push(ClientMessage::SetGuildRetention {
                guild_id,
                days: self.retention_now,
            });
        }
        if self.gate {
            out.push(ClientMessage::SetJoinGate {
                guild_id,
                gate: self.gate_now,
                rules: self.rules_now.clone(),
            });
        }
        if self.panic {
            out.push(ClientMessage::SetPanicMode {
                guild_id,
                on: self.panic_now,
            });
        }
        if self.leveling {
            out.push(ClientMessage::SetGuildLeveling {
                guild_id,
                leveling: self.leveling_now.clone(),
            });
        }
        out
    }
}

/// The member-list order as the dialog sets it: the draft follows, or a later
/// Save would send the old order back.
#[cfg(any(feature = "ui", test))]
pub(crate) fn sort_members(g: &Guild, draft: &mut Leveling, next: MemberSort) -> ClientMessage {
    draft.member_sort = next;
    member_sort(g, next)
}

/// The Roles tab's member-list order applies at once, from what is saved.
pub(crate) fn member_sort(g: &Guild, next: MemberSort) -> ClientMessage {
    let mut saved = g.leveling.clone();
    saved.member_sort = next;
    ClientMessage::SetGuildLeveling {
        guild_id: g.id,
        leveling: saved,
    }
}

/// The channels Leveling offers, and whether a hidden one was left out: a hidden
/// channel never earns (the server's rule, trap 20), so it isn't offered.
pub(crate) fn earning_channels(
    s: &AppState,
    guild_id: Id,
) -> (Vec<crate::protocol::Channel>, bool) {
    let here = || s.channels.iter().filter(|c| c.guild_id == guild_id);
    let any_hidden = here().any(|c| c.is_hidden() && !c.kind.is_divider());
    let mut v: Vec<crate::protocol::Channel> = here()
        .filter(|c| !c.kind.is_divider() && !c.is_hidden())
        .cloned()
        .collect();
    v.sort_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then_with(|| a.name.cmp(&b.name))
    });
    (v, any_hidden)
}

/// "Add rank": 50 above the highest so far, unnamed, with the default emoji.
pub(crate) fn next_tier(tiers: &[crate::protocol::LevelTier]) -> crate::protocol::LevelTier {
    crate::protocol::LevelTier {
        emoji: crate::protocol::DEFAULT_TIER_EMOJI.to_string(),
        xp: tiers
            .iter()
            .map(|t| t.xp)
            .max()
            .map(|m| m + 50)
            .unwrap_or(0),
        name: String::new(),
        color: None,
    }
}

/// The announcement as the server would post it for `who` reaching the first rank
/// (or level 2 without ranks): the same formatter, on the draft as it would be saved.
#[cfg(any(feature = "ui", test))]
pub(crate) fn level_up_preview(draft: &Leveling, who: &str) -> String {
    let l = crate::protocol::sanitize_leveling(draft.clone());
    let xp = l.tiers.first().map(|t| t.xp).unwrap_or(LEVEL_TWO_XP);
    l.level_up_text(who, xp)
}

/// The audit log as Android shows it: newest first, at most `AUDIT_SHOWN`.
#[cfg(feature = "ffi")]
pub(crate) fn audit_shown(s: &AppState, guild: Id) -> Vec<crate::protocol::AuditEntry> {
    s.audit_logs
        .get(&guild)
        .map(|log| log.iter().rev().take(AUDIT_SHOWN).cloned().collect())
        .unwrap_or_default()
}

/// An audit entry as the table shows it: every part already in words.
#[cfg(any(feature = "ui", test))]
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct AuditRow {
    pub actor: String,
    pub actor_key: String,
    pub action: String,
    pub label: &'static str,
    pub target: String,
    pub detail: String,
    pub at_ms: i64,
}

/// The readable name of an action code; one the client doesn't know shows as itself.
#[cfg(any(feature = "ui", test))]
pub(crate) fn audit_label(action: &str, detail: &str) -> Option<&'static str> {
    Some(match action {
        "kick" => "Kicked",
        "ban" => "Banned",
        "unban" => "Lifted the ban on",
        "set_panic_mode" if detail == "false" => "Turned lockdown off",
        "set_panic_mode" => "Turned lockdown on",
        "auto_panic" => "Lockdown turned itself on",
        "set_join_gate" => "Changed what new members must do",
        "channel_access" => "Changed who can see",
        "move_voice" => "Moved between voice channels",
        "disconnect_voice" => "Disconnected from voice",
        _ => return None,
    })
}

/// Who did it, to whom and how, resolved against what this client holds; a key or
/// channel it no longer knows falls back to its short form.
#[cfg(any(feature = "ui", test))]
pub(crate) fn audit_row(s: &AppState, guild: Id, e: &crate::protocol::AuditEntry) -> AuditRow {
    let channel = |id: &str| -> Option<String> {
        let id: Id = id.trim().parse().ok()?;
        let c = s
            .channels
            .iter()
            .find(|c| c.id == id && c.guild_id == guild)?;
        Some(channel_name(c))
    };
    let person = |key: &str| -> String {
        if crate::protocol::is_canonical_pubkey(key) {
            s.display_name(key)
        } else {
            key.to_string()
        }
    };
    let actor = if e.actor_pubkey.is_empty() {
        crate::i18n::label("The server").to_string()
    } else {
        person(&e.actor_pubkey)
    };
    let target = match e.action.as_str() {
        // Logged by name, so a later rename shows the name it had then.
        "channel_access" => s
            .channels
            .iter()
            .find(|c| c.guild_id == guild && c.name == e.target)
            .map(channel_name)
            .unwrap_or_else(|| format!("#{}", e.target)),
        _ if e.target.is_empty() => String::new(),
        _ => person(&e.target),
    };
    let detail = match e.action.as_str() {
        "move_voice" => match e.detail.split_once("->") {
            Some((from, to)) => format!(
                "{} → {}",
                channel(from).unwrap_or_else(|| crate::identity::truncate_pubkey(from.trim())),
                channel(to).unwrap_or_else(|| crate::identity::truncate_pubkey(to.trim())),
            ),
            None => e.detail.clone(),
        },
        "set_join_gate" => match e.detail.as_str() {
            "Open" => crate::i18n::label("Join freely").to_string(),
            "Rules" => crate::i18n::label("Accept rules").to_string(),
            "Pow" => crate::i18n::label("Solve a challenge").to_string(),
            "RulesAndPow" => crate::i18n::label("Rules and challenge").to_string(),
            other => other.to_string(),
        },
        "set_panic_mode" => String::new(),
        _ => e.detail.clone(),
    };
    AuditRow {
        actor,
        actor_key: e.actor_pubkey.clone(),
        label: audit_label(&e.action, &e.detail).unwrap_or(""),
        action: e.action.clone(),
        target,
        detail,
        at_ms: e.at_ms,
    }
}

#[cfg(any(feature = "ui", test))]
fn channel_name(c: &crate::protocol::Channel) -> String {
    match c.kind {
        crate::protocol::ChannelKind::Voice => format!("🔊 {}", c.name),
        _ => format!("#{}", c.name),
    }
}

/// The filter's choices: each action present, once, newest first.
#[cfg(any(feature = "ui", test))]
pub(crate) fn audit_kinds(entries: &[crate::protocol::AuditEntry]) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    for e in entries {
        if !kinds.contains(&e.action) {
            kinds.push(e.action.clone());
        }
    }
    kinds
}

/// "3 min ago" and so on; past a week, the date.
#[cfg(any(feature = "ui", test))]
pub(crate) fn ago(at_ms: i64, now_ms: i64) -> String {
    let secs = (now_ms - at_ms).max(0) / 1000;
    match secs {
        0..60 => crate::i18n::text("just now", &[]),
        60..3600 => crate::i18n::text("{0} min ago", &[(secs / 60).to_string()]),
        3600..86_400 => crate::i18n::text("{0} h ago", &[(secs / 3600).to_string()]),
        86_400..604_800 => crate::i18n::text("{0} d ago", &[(secs / 86_400).to_string()]),
        _ => full_date(at_ms),
    }
}

#[cfg(any(feature = "ui", test))]
pub(crate) fn full_date(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub(crate) fn provenance(added_by: &str, adder: &str, created_ms: i64) -> Option<String> {
    let when = (created_ms > 0)
        .then(|| chrono::DateTime::from_timestamp_millis(created_ms))
        .flatten()
        .map(|t| t.format("%Y-%m-%d").to_string());
    match (added_by.is_empty(), when) {
        (false, Some(when)) => Some(format!("added by {adder} · {when}")),
        (false, None) => Some(format!("added by {adder}")),
        (true, Some(when)) => Some(format!("added {when}")),
        (true, None) => None,
    }
}

/// An emoji's name as typed, `:wave:` or `Wave`, as the server takes it.
pub(crate) fn emoji_code(raw: &str) -> Result<String, &'static str> {
    let code = raw.trim().trim_matches(':').to_ascii_lowercase();
    if crate::protocol::valid_shortcode(&code) {
        Ok(code)
    } else {
        Err(BAD_SHORTCODE)
    }
}

/// A picked emoji file as it is sent: unchanged, with the type it came with.
pub(crate) fn emoji_image(bytes: &[u8], mime: Option<String>) -> Result<String, &'static str> {
    if bytes.len() > MAX_EMOJI_BYTES {
        return Err(EMOJI_TOO_LARGE);
    }
    let mime = mime
        .filter(|m| m.starts_with("image/"))
        .unwrap_or_else(|| "image/png".to_string());
    Ok(crate::chat_image::data_url(&mime, bytes))
}

/// A first guess at an emoji's name from its file: `Party Parrot.gif` → `party_parrot`.
#[cfg(any(feature = "ui", test))]
pub(crate) fn emoji_name_from_file(file_name: &str) -> String {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let mut out = String::new();
    for c in stem.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_');
    out.chars()
        .take(crate::protocol::MAX_SHORTCODE_LEN)
        .collect()
}

/// Search in Emoji and Soundboard: by name, ignoring case and colons.
#[cfg(any(feature = "ui", test))]
pub(crate) fn name_matches(name: &str, query: &str) -> bool {
    let q = query.trim().trim_matches(':').to_lowercase();
    q.is_empty() || name.to_lowercase().contains(&q)
}

pub(crate) fn add_emoji(
    gateway: &GatewayTx,
    guild_id: Id,
    shortcode: &str,
    image: Option<String>,
) -> Result<(), &'static str> {
    let Some(image) = image else {
        return Err(NO_PICTURE);
    };
    let shortcode = emoji_code(shortcode)?;
    gateway.send(ClientMessage::CreateGuildEmoji {
        guild_id,
        shortcode,
        image,
    });
    Ok(())
}

/// Rename's Save: a name that would be refused is not sent.
pub(crate) fn rename_emoji(gateway: &GatewayTx, guild_id: Id, emoji_id: Id, raw: &str) -> bool {
    let Ok(shortcode) = emoji_code(raw) else {
        return false;
    };
    gateway.send(ClientMessage::RenameGuildEmoji {
        guild_id,
        emoji_id,
        shortcode,
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: i64 = 1_786_708_800_000;

    #[test]
    fn a_complete_record_names_both() {
        assert_eq!(
            provenance("abc", "alice", WHEN).as_deref(),
            Some("added by alice · 2026-08-14")
        );
    }

    #[test]
    fn missing_halves_drop_out_rather_than_lying() {
        assert_eq!(
            provenance("abc", "alice", 0).as_deref(),
            Some("added by alice")
        );
        assert_eq!(
            provenance("", "", WHEN).as_deref(),
            Some("added 2026-08-14")
        );
        assert_eq!(provenance("", "", 0), None);
    }

    #[test]
    fn a_pre_epoch_timestamp_is_treated_as_absent() {
        assert_eq!(
            provenance("abc", "alice", -1).as_deref(),
            Some("added by alice")
        );
    }

    fn guild() -> Guild {
        serde_json::from_value(serde_json::json!({
            "id": Id::from_u128(1), "name": "Club", "owner_pubkey": "me"
        }))
        .unwrap()
    }

    #[test]
    fn save_sends_only_what_moved() {
        let g = guild();
        let limits = ServerLimits::default();
        let mut d = Draft::of(&g, &limits);
        assert!(!changes(&g, &limits, &d).dirty());
        assert!(changes(&g, &limits, &d).messages(g.id).is_empty());
        d.description = "  readers  ".into();
        d.panic_mode = true;
        let c = changes(&g, &limits, &d);
        assert!(c.unsaved(GuildTab::Overview) && c.unsaved(GuildTab::Access));
        assert!(!c.unsaved(GuildTab::Moderation) && !c.unsaved(GuildTab::Leveling));
        let sent = c.messages(g.id);
        assert_eq!(sent.len(), 2);
        assert!(matches!(
            &sent[0],
            ClientMessage::SetGuildProfile { description: Some(d), .. } if d == "readers"
        ));
        assert!(matches!(
            sent[1],
            ClientMessage::SetPanicMode { on: true, .. }
        ));
        d.name = "   ".into();
        assert!(changes(&g, &limits, &d).messages(g.id).is_empty());
    }

    #[test]
    fn what_applies_at_once_never_counts_as_unsaved() {
        let mut g = guild();
        let limits = ServerLimits::default();
        let mut d = Draft::of(&g, &limits);
        let sent = sort_members(&g, &mut d.leveling, MemberSort::Rank);
        assert!(matches!(
            &sent,
            ClientMessage::SetGuildLeveling { leveling, .. }
                if leveling.member_sort == MemberSort::Rank && leveling.per_message == g.leveling.per_message
        ));
        // Before the server's echo and after it.
        assert!(!changes(&g, &limits, &d).dirty());
        g.leveling.member_sort = MemberSort::Rank;
        assert!(!changes(&g, &limits, &d).dirty());

        d.leveling.per_message += 1;
        let c = changes(&g, &limits, &d);
        assert!(c.unsaved(GuildTab::Leveling));
        assert!(matches!(
            &c.messages(g.id)[0],
            ClientMessage::SetGuildLeveling { leveling, .. } if leveling.member_sort == MemberSort::Rank
        ));
        d.description = "x".into();
        d.private = true;
        d.retention = "7".into();
        d.panic_mode = true;
        let c = changes(&g, &limits, &d);
        for tab in [GuildTab::Roles, GuildTab::Emoji, GuildTab::Soundboard] {
            assert!(tab.applies_at_once() && !c.unsaved(tab), "{tab:?}");
        }
        for tab in [
            GuildTab::Overview,
            GuildTab::Access,
            GuildTab::Moderation,
            GuildTab::Leveling,
        ] {
            assert!(!tab.applies_at_once() && c.unsaved(tab), "{tab:?}");
        }
    }

    #[test]
    fn the_menu_groups_only_what_the_member_may_use() {
        let all = [
            GuildTab::Overview,
            GuildTab::Access,
            GuildTab::Moderation,
            GuildTab::Leveling,
            GuildTab::Roles,
            GuildTab::Emoji,
            GuildTab::Soundboard,
        ];
        let m = menu(&all);
        assert_eq!(
            m.iter().map(|(g, _)| *g).collect::<Vec<_>>(),
            ["Guild", "Community", "Expression"]
        );
        assert_eq!(
            m[0].1,
            [GuildTab::Overview, GuildTab::Access, GuildTab::Roles]
        );
        assert_eq!(menu(&[GuildTab::Roles]), [("Guild", vec![GuildTab::Roles])]);
    }

    #[test]
    fn the_announcement_preview_fills_the_tokens() {
        let mut l = Leveling {
            level_up_message: "{user} is now {rankEmoji} {rank}".into(),
            ..Default::default()
        };
        l.tiers.push(crate::protocol::LevelTier {
            emoji: "🌱".into(),
            xp: 10,
            name: "Sprout".into(),
            color: None,
        });
        assert_eq!(level_up_preview(&l, "ana"), "@ana is now 🌱 Sprout");
        l.level_up_message = "  ".into();
        assert!(level_up_preview(&l, "ana").starts_with("Congratulations @ana"));
    }

    #[test]
    fn a_file_name_becomes_an_emoji_name_and_search_ignores_case() {
        assert_eq!(emoji_name_from_file("Party Parrot.gif"), "party_parrot");
        assert_eq!(emoji_name_from_file("--x--.png"), "x");
        assert_eq!(
            emoji_name_from_file(&format!("{}.png", "a".repeat(40))).len(),
            crate::protocol::MAX_SHORTCODE_LEN
        );
        assert!(name_matches("party_parrot", ":Parrot"));
        assert!(name_matches("airhorn", " "));
        assert!(!name_matches("airhorn", "laugh"));
    }

    #[test]
    fn the_audit_log_reads_as_words() {
        let gid = Id::from_u128(1);
        let mut s = AppState::empty();
        let voice: crate::protocol::Channel = serde_json::from_value(serde_json::json!({
            "id": Id::from_u128(7), "guild_id": gid, "name": "Chill", "kind": "voice", "position": 0
        }))
        .unwrap();
        let text: crate::protocol::Channel = serde_json::from_value(serde_json::json!({
            "id": Id::from_u128(8), "guild_id": gid, "name": "reglas", "kind": "text", "position": 1
        }))
        .unwrap();
        s.channels = vec![voice.clone(), text];
        let mover = "a".repeat(64);
        let entry = |action: &str, target: &str, detail: &str| crate::protocol::AuditEntry {
            at_ms: 1,
            actor_pubkey: mover.clone(),
            action: action.into(),
            target: target.into(),
            detail: detail.into(),
        };
        let gone = Id::from_u128(9);
        let moved = audit_row(
            &s,
            gid,
            &entry(
                "move_voice",
                &"b".repeat(64),
                &format!("{} -> {gone}", voice.id),
            ),
        );
        assert_eq!(moved.label, "Moved between voice channels");
        assert!(moved.detail.starts_with("🔊 Chill → "), "{}", moved.detail);
        assert!(!moved.detail.contains(&gone.to_string()));
        assert!(moved.actor.len() < 64 && moved.target.len() < 64);

        let access = audit_row(&s, gid, &entry("channel_access", "reglas", "roles"));
        assert_eq!(
            (access.label, access.target.as_str()),
            ("Changed who can see", "#reglas")
        );
        assert_eq!(
            audit_row(&s, gid, &entry("set_panic_mode", "", "false")).label,
            "Turned lockdown off"
        );
        assert_eq!(audit_row(&s, gid, &entry("future_thing", "", "")).label, "");
        assert_eq!(
            audit_kinds(&[
                entry("kick", "", ""),
                entry("ban", "", ""),
                entry("kick", "", "")
            ]),
            ["kick", "ban"]
        );
        assert_eq!(ago(0, 30_000), "just now");
        assert_eq!(ago(0, 5 * 60_000), "5 min ago");
        assert_eq!(ago(0, 3 * 86_400_000), "3 d ago");
    }

    #[test]
    fn leveling_is_compared_as_the_server_will_store_it() {
        let g = guild();
        let limits = ServerLimits::default();
        let mut d = Draft::of(&g, &limits);
        d.leveling.per_message = u32::MAX;
        let c = changes(&g, &limits, &d);
        assert!(c.leveling);
        match &c.messages(g.id)[0] {
            ClientMessage::SetGuildLeveling { leveling, .. } => {
                assert_eq!(leveling.per_message, crate::protocol::MAX_XP_PER_ACTION)
            }
            other => panic!("{other:?}"),
        }
        d.leveling = g.leveling.clone();
        d.retention = "99999".into();
        let c = changes(&g, &limits, &d);
        assert!(c.retention && !c.leveling);
        assert!(matches!(
            c.messages(g.id)[0],
            ClientMessage::SetGuildRetention {
                days: Some(3650),
                ..
            }
        ));
    }

    #[test]
    fn tabs_follow_what_the_member_may_do() {
        let none = Abilities {
            manage: false,
            roles: false,
            emojis: false,
            sounds: false,
            ban: false,
            owner: false,
            kick: false,
        };
        assert!(tabs(none).is_empty());
        assert_eq!(
            tabs(Abilities {
                roles: true,
                ..none
            }),
            [GuildTab::Roles]
        );
        assert_eq!(
            tabs(Abilities {
                manage: true,
                sounds: true,
                ..none
            })
            .len(),
            5
        );
        assert_eq!(emoji_code(" :Wave: "), Ok("wave".into()));
        assert_eq!(emoji_code("x"), Err(BAD_SHORTCODE));
        assert_eq!(
            emoji_image(&[0; MAX_EMOJI_BYTES + 1], None),
            Err(EMOJI_TOO_LARGE)
        );
        assert!(
            emoji_image(&[1, 2], Some("text/plain".into()))
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }
}
