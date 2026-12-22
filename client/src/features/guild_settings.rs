use dioxus::prelude::*;

use super::form_kit::{Card, ChoiceOption, Choices, Switch, icon};
pub use crate::guild_settings_form::GuildTab;
pub(crate) use crate::guild_settings_form::provenance;
use crate::guild_settings_form::{self as form, Draft};
use crate::protocol::{Id, JoinGate, Leveling};
use crate::state::{use_app_state, use_gateway};

/// Everything Save covers, one signal per field, so each tab edits the same draft.
#[derive(Clone, Copy, PartialEq)]
struct Drafts {
    name: Signal<String>,
    description: Signal<String>,
    icon: Signal<Option<String>>,
    banner: Signal<Option<String>>,
    private: Signal<bool>,
    retention: Signal<String>,
    gate: Signal<JoinGate>,
    rules: Signal<String>,
    leveling: Signal<Leveling>,
    panic_mode: Signal<bool>,
}

impl Drafts {
    fn read(&self) -> Draft {
        Draft {
            name: (self.name)(),
            description: (self.description)(),
            icon: (self.icon)(),
            banner: (self.banner)(),
            private: (self.private)(),
            retention: (self.retention)(),
            gate: (self.gate)(),
            rules: (self.rules)(),
            leveling: (self.leveling)(),
            panic_mode: (self.panic_mode)(),
        }
    }

    fn set(mut self, d: Draft) {
        self.name.set(d.name);
        self.description.set(d.description);
        self.icon.set(d.icon);
        self.banner.set(d.banner);
        self.private.set(d.private);
        self.retention.set(d.retention);
        self.gate.set(d.gate);
        self.rules.set(d.rules);
        self.leveling.set(d.leveling);
        self.panic_mode.set(d.panic_mode);
    }
}

#[component]
pub fn GuildSettingsDialog(
    guild_id: Id,
    #[props(default = GuildTab::Overview)] open_on: GuildTab,
    on_close: EventHandler<()>,
) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();

    let guild = use_memo(move || {
        state
            .read()
            .guilds
            .iter()
            .find(|g| g.id == guild_id)
            .cloned()
    });
    let can = form::abilities(&state.read(), guild_id);

    {
        let gw = gateway.clone();
        let fetch_bans = can.ban;
        use_hook(move || form::open(&gw, guild_id, fetch_bans));
    }

    let initial = use_hook(move || {
        let s = state.read();
        let guild = s.guilds.iter().find(|g| g.id == guild_id);
        guild
            .map(|g| Draft::of(g, &s.server_info.limits))
            .unwrap_or_else(|| Draft {
                name: String::new(),
                description: String::new(),
                icon: None,
                banner: None,
                private: false,
                retention: String::new(),
                gate: JoinGate::default(),
                rules: String::new(),
                leveling: Leveling::default(),
                panic_mode: false,
            })
    });
    let drafts = Drafts {
        name: use_signal(|| initial.name.clone()),
        description: use_signal(|| initial.description.clone()),
        icon: use_signal(|| initial.icon.clone()),
        banner: use_signal(|| initial.banner.clone()),
        private: use_signal(|| initial.private),
        retention: use_signal(|| initial.retention.clone()),
        gate: use_signal(|| initial.gate),
        rules: use_signal(|| initial.rules.clone()),
        leveling: use_signal(|| initial.leveling.clone()),
        panic_mode: use_signal(|| initial.panic_mode),
    };
    let mut editing_rules = use_signal(|| false);
    let mut upload_note = use_signal(|| None::<String>);
    let mut phase = use_signal(|| SavePhase::Idle);
    let mut asking_discard = use_signal(|| false);
    let mut awaiting_echo = use_signal(|| false);

    use_hook(|| {
        super::focus::remember_opener();
        super::focus::focus_first(DIALOG);
    });
    use_drop(super::focus::restore_opener);

    // What we picked is a data URL; what comes back is a `media:` sentinel for
    // the same bytes, so adopting the echo is what stops the form reading dirty.
    use_effect(move || {
        let Some(g) = guild() else { return };
        if *awaiting_echo.peek() {
            awaiting_echo.set(false);
            let (mut icon, mut banner) = (drafts.icon, drafts.banner);
            icon.set(g.icon_image);
            banner.set(g.banner);
        }
    });

    let Some(g) = guild() else {
        return rsx! { Fragment {} };
    };

    let changes = form::changes(&g, &state.read().server_info.limits, &drafts.read());
    let dirty = changes.dirty();
    let name_empty = changes.name_empty;

    // "Saved." shows once the echo makes the form clean, then the bar hides.
    if !dirty && phase() == SavePhase::Saving {
        phase.set(SavePhase::Saved);
        spawn(async move {
            gromi_rt::time::sleep(std::time::Duration::from_secs(2)).await;
            if phase() == SavePhase::Saved {
                phase.set(SavePhase::Idle);
            }
        });
    }

    let mut save_all = {
        let gateway = gateway.clone();
        let changes = changes.clone();
        move || {
            if changes.name_empty {
                return;
            }
            if changes.profile {
                awaiting_echo.set(true);
            }
            for message in changes.messages(guild_id) {
                gateway.send(message);
            }
            phase.set(SavePhase::Saving);
            spawn(async move {
                gromi_rt::time::sleep(SAVE_PATIENCE).await;
                if phase() == SavePhase::Saving {
                    phase.set(SavePhase::Idle);
                }
            });
        }
    };
    let reset = use_callback(move |()| {
        let Some(g) = guild.peek().clone() else {
            return;
        };
        drafts.set(Draft::of(&g, &state.peek().server_info.limits));
        upload_note.set(None);
        editing_rules.set(false);
        phase.set(SavePhase::Idle);
    });
    let try_close = use_callback(move |()| {
        if dirty {
            asking_discard.set(true);
        } else {
            on_close.call(());
        }
    });

    let allowed = form::tabs(can);
    let menu = form::menu(&allowed);
    let first_tab = allowed.first().copied().unwrap_or(GuildTab::Overview);
    let mut tab = use_signal(move || open_on);
    let current = if allowed.contains(&tab()) {
        tab()
    } else {
        first_tab
    };
    let tab_title = crate::i18n::label(current.label());
    let tab_blurb = crate::i18n::label(current.blurb());
    let emoji_count = state.read().emojis_of(guild_id).len();
    let sound_count = state.read().sounds_of(guild_id).len();
    let meter = |t: GuildTab| match t {
        GuildTab::Emoji => Some((emoji_count, crate::protocol::MAX_EMOJIS_PER_GUILD)),
        GuildTab::Soundboard => Some((sound_count, crate::protocol::MAX_SOUNDS_PER_GUILD)),
        _ => None,
    };
    let unsaved_in: Vec<String> = allowed
        .iter()
        .filter(|t| changes.unsaved(**t))
        .map(|t| crate::i18n::label(t.label()).to_string())
        .collect();
    let bar = match phase() {
        _ if dirty && phase() != SavePhase::Saving => Some(BarState::Unsaved),
        SavePhase::Saving => Some(BarState::Saving),
        SavePhase::Saved => Some(BarState::Saved),
        SavePhase::Idle => None,
    };

    let guild_picture = rsx! {
        GuildPicture { guild_id, icon: g.icon_image.clone(), name: g.name.clone(), class: "dxf-gs-picture" }
    };

    rsx! {
        div {
            class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
            onclick: move |_| try_close.call(()),
            super::form_kit::KitStyle {}
            style { {include_str!("../../assets/guild_settings.css")} }
            div {
                id: DIALOG,
                // Fixed, not shrink-wrapped, so switching tabs moves nothing.
                class: "dxf-sheet dxf-modal-in dxf-kit-dialog dxf-gs-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "dxf-gs-title",
                "data-dxf-steady": "true",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DIALOG) {
                        try_close.call(());
                    }
                },
                super::form_kit::DialogHead {
                    title_id: "dxf-gs-title",
                    title: crate::i18n::text("Guild settings", &[]),
                    sub: g.name.clone(),
                    picture: guild_picture,
                    on_close: move |_| try_close.call(()),
                }
                div { class: "dxf-gs-body",
                    nav { class: "dxf-gs-nav", aria_label: crate::i18n::text("Guild settings", &[]),
                        for (group, tabs) in menu.iter().cloned() {
                            div { key: "{group}", class: "dxf-gs-group",
                                div { class: "dxf-kit-overline dxf-gs-group-title", {crate::i18n::label(group)} }
                                for t in tabs.iter().copied() {
                                    {
                                        let label = crate::i18n::label(t.label()).to_string();
                                        let full = meter(t).is_some_and(|(n, max)| n >= max);
                                        let count = meter(t).map(|(n, max)| if full {
                                            crate::i18n::text("FULL", &[])
                                        } else {
                                            format!("{n}/{max}")
                                        });
                                        let unsaved = changes.unsaved(t);
                                        rsx! {
                                            button {
                                                key: "{label}",
                                                r#type: "button",
                                                class: "dxf-gs-nav-item",
                                                aria_current: if current == t { "page" } else { "false" },
                                                aria_label: if unsaved { crate::i18n::text("{0}, unsaved changes", std::slice::from_ref(&label)) } else { label.clone() },
                                                title: "{label}",
                                                onclick: move |_| tab.set(t),
                                                {icon(tab_icon(t))}
                                                span { class: "dxf-gs-nav-label", "{label}" }
                                                if let Some(count) = count {
                                                    span { class: if full { "dxf-gs-nav-count dxf-gs-full" } else { "dxf-gs-nav-count" }, "{count}" }
                                                }
                                                if unsaved {
                                                    span {
                                                        class: "dxf-gs-dot",
                                                        title: crate::i18n::text("Unsaved changes here", &[]),
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "dxf-gs-main",
                        div { class: "dxf-gs-tab-head",
                            div { class: "dxf-gs-tab-text",
                                div { class: "dxf-gs-tab-title-row",
                                    h3 { class: "dxf-kit-display dxf-gs-tab-title", "{tab_title}" }
                                    if current.applies_at_once() {
                                        super::form_kit::AtOnceChip {}
                                    }
                                }
                                p { class: "dxf-kit-help", "{tab_blurb}" }
                            }
                            if let Some((n, max)) = meter(current) {
                                super::form_kit::Meter { n, max }
                            }
                        }
                        div { class: "dxf-gs-scroll",
                            match current {
                                GuildTab::Overview => rsx! { OverviewTab { guild_id, drafts, name_empty, upload_note } },
                                GuildTab::Access => rsx! { AccessTab { guild_id, drafts, editing_rules } },
                                GuildTab::Moderation => rsx! {
                                    super::guild_moderation::ModerationTab { guild_id, retention: drafts.retention, can_kick: can.kick, can_ban: can.ban }
                                },
                                GuildTab::Leveling => rsx! {
                                    super::guild_leveling::LevelingEditor { guild_id, draft: drafts.leveling }
                                },
                                GuildTab::Roles => rsx! {
                                    super::roles::RolesTab { guild_id, leveling: drafts.leveling, can_manage: can.manage }
                                },
                                GuildTab::Emoji => rsx! { super::guild_emoji::EmojiSettings { guild_id } },
                                GuildTab::Soundboard => rsx! { super::soundboard::SoundSettings { guild_id } },
                            }
                        }
                        if let Some(bar) = bar {
                            div { class: "dxf-gs-float", role: "status",
                                match bar {
                                    BarState::Unsaved => rsx! {
                                        span { class: "dxf-gs-dot" }
                                        span { class: "dxf-gs-float-text",
                                            if name_empty {
                                                span { class: "dxf-kit-error", {crate::i18n::text("A guild needs a name.", &[])} }
                                            } else {
                                                {crate::i18n::text("Unsaved changes in {0}", &[unsaved_in.join(", ")])}
                                            }
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-btn-quiet",
                                            onclick: move |_| reset.call(()),
                                            {crate::i18n::text("Discard", &[])}
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-cta",
                                            disabled: name_empty,
                                            onclick: move |_| save_all(),
                                            {icon(super::icons::CHECK)}
                                            {crate::i18n::text("Save changes", &[])}
                                        }
                                    },
                                    BarState::Saving => rsx! {
                                        span { class: "dxf-gs-float-text", {crate::i18n::text("Saving…", &[])} }
                                    },
                                    BarState::Saved => rsx! {
                                        span { class: "dxf-gs-saved", {icon(super::icons::CHECK)} }
                                        span { class: "dxf-gs-float-text", {crate::i18n::text("Saved.", &[])} }
                                    },
                                }
                            }
                        }
                    }
                }
                if asking_discard() {
                    super::form_kit::DiscardPrompt {
                        on_keep: move |_| {
                            asking_discard.set(false);
                            super::focus::focus_first(DIALOG);
                        },
                        on_discard: move |_| {
                            asking_discard.set(false);
                            on_close.call(());
                        },
                    }
                }
            }
        }
    }
}

const DIALOG: &str = "dxf-gs-dialog";
/// How long "Saving…" waits for the echo before the bar goes back to unsaved.
const SAVE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, Copy, PartialEq)]
enum SavePhase {
    Idle,
    Saving,
    Saved,
}

#[derive(Clone, Copy, PartialEq)]
enum BarState {
    Unsaved,
    Saving,
    Saved,
}

fn tab_icon(t: GuildTab) -> &'static str {
    use super::icons;
    match t {
        GuildTab::Overview => icons::GEAR,
        GuildTab::Access => icons::SHIELD,
        GuildTab::Moderation => icons::USER_X,
        GuildTab::Leveling => icons::AWARD,
        GuildTab::Roles => icons::USERS,
        GuildTab::Emoji => icons::SMILE,
        GuildTab::Soundboard => icons::SOUNDBOARD,
    }
}

/// A guild's picture, or its initials on a colour taken from its id.
#[component]
fn GuildPicture(
    guild_id: Id,
    icon: Option<String>,
    name: String,
    #[props(into)] class: String,
) -> Element {
    let state = use_app_state();
    let src = icon
        .as_deref()
        .and_then(|i| crate::image_assets::media_uri(&state.read(), i));
    let tint = crate::identity::signature_accent(&guild_id.to_string());
    rsx! {
        span {
            class: "{class}",
            style: "color: {tint}; background-color: color-mix(in srgb, {tint} 16%, transparent);",
            if let Some(src) = src {
                img { src: "{src}", alt: "" }
            } else {
                {super::guilds::initials(&name)}
            }
        }
    }
}

#[component]
fn OverviewTab(
    guild_id: Id,
    drafts: Drafts,
    name_empty: bool,
    upload_note: Signal<Option<String>>,
) -> Element {
    let state = use_app_state();
    let Drafts {
        mut name,
        mut description,
        mut icon,
        mut banner,
        ..
    } = drafts;
    // A short `/image-data/` path, not the base64 original: inlined, a 2 MB
    // banner rode the dialog's first edit and held the whole dialog back.
    let banner_src = banner().and_then(|b| crate::image_assets::media_uri(&state.read(), &b));
    let banner_style = banner_src
        .as_deref()
        .map(|src| format!("background-image: url(\"{src}\");"))
        .unwrap_or_default();
    let shown_name = if name().trim().is_empty() {
        crate::i18n::text("Guild name", &[])
    } else {
        name().trim().to_string()
    };
    let shown_description = description().trim().to_string();
    let members = state.read().members_of(guild_id).len();
    let name_count = name().chars().count();
    let description_count = description().chars().count();
    let mut pick_note = move |(url, note): (Option<String>, Option<String>),
                              target: Signal<Option<String>>| {
        upload_note.set(note);
        if url.is_some() {
            let mut target = target;
            target.set(url);
        }
    };

    rsx! {
        div { class: "dxf-gs-split",
            div { class: "dxf-gs-col",
                Card { icon_svg: super::icons::TYPE, title: crate::i18n::text("Name and description", &[]),
                    div { class: "dxf-kit-field",
                        label { class: "dxf-kit-label", r#for: "dxf-gs-name", {crate::i18n::text("Guild name", &[])} }
                        input {
                            id: "dxf-gs-name",
                            class: "dxf-input",
                            maxlength: form::NAME_MAX_CHARS as i64,
                            aria_invalid: "{name_empty}",
                            value: "{name}",
                            oninput: move |e| name.set(e.value()),
                        }
                        div { class: "dxf-gs-field-foot",
                            if name_empty {
                                span { class: "dxf-kit-error", {crate::i18n::text("A guild needs a name.", &[])} }
                            }
                            span { class: "dxf-gs-count", "{name_count}/{form::NAME_MAX_CHARS}" }
                        }
                    }
                    div { class: "dxf-kit-field",
                        label { class: "dxf-kit-label", r#for: "dxf-gs-description", {crate::i18n::text("Description", &[])} }
                        textarea {
                            id: "dxf-gs-description",
                            class: "dxf-input",
                            rows: 3,
                            maxlength: form::DESCRIPTION_MAX_CHARS as i64,
                            placeholder: crate::i18n::text("Describe this guild…", &[]),
                            value: "{description}",
                            oninput: move |e| description.set(e.value()),
                        }
                        div { class: "dxf-gs-field-foot",
                            span { class: "dxf-gs-count", "{description_count}/{form::DESCRIPTION_MAX_CHARS}" }
                        }
                    }
                }
                Card {
                    icon_svg: super::icons::IMAGE,
                    title: crate::i18n::text("Icon and banner", &[]),
                    sub: format!(
                        "{}{}",
                        crate::i18n::text("Icon: square works best. Banner: wide (about 4:1). ", &[]),
                        crate::i18n::label(crate::features::profiles::IMAGE_HELP)
                    ),
                    div { class: "dxf-gs-art",
                        div { class: "dxf-gs-banner", style: "{banner_style}",
                            if banner_src.is_none() {
                                span { class: "dxf-gs-banner-empty", {crate::i18n::text("no banner", &[])} }
                            }
                            div { class: "dxf-gs-on-banner-row",
                                ImagePickButton {
                                    label: crate::i18n::text("Change banner", &[]),
                                    shape: crate::features::image_editor::CropShape::Banner,
                                    class: "dxf-gs-on-banner",
                                    icon_svg: super::icons::IMAGE,
                                    onpicked: move |picked| pick_note(picked, banner),
                                }
                                if banner().is_some() {
                                    button {
                                        r#type: "button",
                                        class: "dxf-gs-on-banner dxf-gs-round",
                                        aria_label: crate::i18n::text("Clear banner", &[]),
                                        title: crate::i18n::text("Clear banner", &[]),
                                        onclick: move |_| banner.set(None),
                                        {super::form_kit::icon(super::icons::CLOSE)}
                                    }
                                }
                            }
                        }
                        div { class: "dxf-gs-icon-row",
                            GuildPicture { guild_id, icon: icon(), name: shown_name.clone(), class: "dxf-gs-icon-big" }
                            div { class: "dxf-gs-icon-actions",
                                ImagePickButton {
                                    label: crate::i18n::text("Change icon", &[]),
                                    shape: crate::features::image_editor::CropShape::Square,
                                    icon_svg: super::icons::IMAGE,
                                    onpicked: move |picked| pick_note(picked, icon),
                                }
                                if icon().is_some() {
                                    button {
                                        r#type: "button",
                                        class: "dxf-kit-link",
                                        onclick: move |_| icon.set(None),
                                        {crate::i18n::text("Clear icon", &[])}
                                    }
                                }
                            }
                        }
                    }
                    if let Some(note) = upload_note() {
                        p { class: "dxf-gs-warn-text", role: "alert", "{note}" }
                    }
                }
            }
            aside { class: "dxf-gs-aside", aria_label: crate::i18n::text("Preview", &[]),
                span { class: "dxf-kit-overline", {crate::i18n::text("In the channel list", &[])} }
                div { class: "dxf-gs-pv-panel",
                    if banner_src.is_some() {
                        div { class: "dxf-gs-pv-panel-banner", style: "{banner_style}" }
                    }
                    div { class: "dxf-gs-pv-panel-head",
                        span { class: "dxf-kit-display dxf-gs-pv-name", "{shown_name}" }
                        {super::form_kit::icon(super::icons::CHEVRON_DOWN)}
                    }
                    div { class: "dxf-gs-pv-row", {super::form_kit::icon(super::icons::HASH)} span { "general" } }
                }
                span { class: "dxf-kit-overline", {crate::i18n::text("In browse and invites", &[])} }
                div { class: "dxf-gs-pv-card",
                    div { class: "dxf-gs-pv-card-banner", style: "{banner_style}" }
                    div { class: "dxf-gs-pv-card-body",
                        GuildPicture { guild_id, icon: icon(), name: shown_name.clone(), class: "dxf-gs-pv-card-icon" }
                        span { class: "dxf-kit-display dxf-gs-pv-name", "{shown_name}" }
                        if shown_description.is_empty() {
                            p { class: "dxf-kit-help dxf-gs-pv-empty", {crate::i18n::text("No description yet", &[])} }
                        } else {
                            p { class: "dxf-kit-bio", "{shown_description}" }
                        }
                        span { class: "dxf-kit-note",
                            {super::form_kit::icon(super::icons::USERS)}
                            {crate::i18n::plural("{0} member", "{0} members", members)}
                        }
                    }
                }
                p { class: "dxf-kit-help", {crate::i18n::text("The preview updates as you type.", &[])} }
            }
        }
    }
}

#[component]
fn AccessTab(guild_id: Id, drafts: Drafts, editing_rules: Signal<bool>) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let Drafts {
        mut private,
        mut gate,
        rules,
        mut panic_mode,
        ..
    } = drafts;
    let invite = use_memo(move || state.read().invites.get(&guild_id).cloned());
    let mut copied = use_signal(|| false);

    let gates = [
        JoinGate::Open,
        JoinGate::Rules,
        JoinGate::Pow,
        JoinGate::RulesAndPow,
    ];
    let gate_options: Vec<ChoiceOption> = gates
        .iter()
        .map(|g| match g {
            JoinGate::Open => ChoiceOption {
                icon: super::icons::LOG_OUT,
                title: crate::i18n::text("Join freely", &[]),
                help: crate::i18n::text("Anyone can join instantly.", &[]),
            },
            JoinGate::Rules => ChoiceOption {
                icon: super::icons::CHECK_CIRCLE,
                title: crate::i18n::text("Accept rules", &[]),
                help: crate::i18n::text(
                    "Members see the rules and must accept before joining.",
                    &[],
                ),
            },
            JoinGate::Pow => ChoiceOption {
                icon: super::icons::CPU,
                title: crate::i18n::text("Solve a challenge", &[]),
                help: crate::i18n::text(
                    "Members' devices solve a proof-of-work — slows automated raids.",
                    &[],
                ),
            },
            JoinGate::RulesAndPow => ChoiceOption {
                icon: super::icons::SHIELD,
                title: crate::i18n::text("Rules and challenge", &[]),
                help: crate::i18n::text(
                    "Members accept the rules, then their devices solve a proof-of-work.",
                    &[],
                ),
            },
        })
        .collect();
    let gate_at = gates.iter().position(|g| *g == gate()).unwrap_or(0);
    let no_rules = rules().trim().is_empty();

    rsx! {
        Card { icon_svg: super::icons::GLOBE, title: crate::i18n::text("Who can find it", &[]),
            Choices {
                label: crate::i18n::text("Who can find it", &[]),
                options: vec![
                    ChoiceOption {
                        icon: super::icons::GLOBE,
                        title: crate::i18n::text("Public", &[]),
                        help: crate::i18n::text("Listed in browse and on the globe.", &[]),
                    },
                    ChoiceOption {
                        icon: super::icons::LOCK,
                        title: crate::i18n::text("Private", &[]),
                        help: crate::i18n::text("Hidden. People join with the invite code.", &[]),
                    },
                ],
                selected: usize::from(private()),
                onpick: move |i| private.set(i == 1),
            }
        }
        Card {
            icon_svg: super::icons::LINK,
            title: crate::i18n::text("Invite code", &[]),
            sub: crate::i18n::text("Share it with people you want here.", &[]),
            at_once: true,
            div { class: "dxf-gs-invite",
                code { class: "dxf-gs-code dxf-kit-mono", aria_label: crate::i18n::text("Invite code", &[]),
                    {invite().unwrap_or_else(|| "…".into())}
                }
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet",
                    disabled: invite().is_none(),
                    onclick: move |_| {
                        if let Some(code) = invite() {
                            copied.set(crate::clipboard::copy_text(&code));
                        }
                    },
                    {icon(super::icons::COPY)}
                    if copied() { {crate::i18n::text("Copied!", &[])} } else { {crate::i18n::text("Copy", &[])} }
                }
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet",
                    title: crate::i18n::text("Invalidate the current code and mint a new one", &[]),
                    onclick: move |_| {
                        copied.set(false);
                        crate::invites::rotate(&gateway, guild_id);
                    },
                    {icon(super::icons::REFRESH)}
                    {crate::i18n::text("New code", &[])}
                }
            }
            p { class: "dxf-kit-help", {crate::i18n::text("A new code stops the old one working straight away.", &[])} }
        }
        Card { icon_svg: super::icons::CHECK_CIRCLE, title: crate::i18n::text("What new members must do", &[]),
            Choices {
                label: crate::i18n::text("What new members must do", &[]),
                options: gate_options,
                selected: gate_at,
                onpick: move |i: usize| gate.set(gates[i]),
            }
            if gate().asks_rules() {
                if editing_rules() {
                    RulesEditor { rules, on_done: move |_| editing_rules.set(false) }
                } else if no_rules {
                    div { class: "dxf-gs-warn", role: "alert",
                        {icon(super::icons::ALERT)}
                        span { class: "dxf-gs-warn-text", {crate::i18n::text("Members must accept the rules, but no rules are written yet.", &[])} }
                        button {
                            r#type: "button",
                            class: "dxf-cta dxf-btn-sm",
                            onclick: move |_| editing_rules.set(true),
                            {icon(super::icons::PENCIL)}
                            {crate::i18n::text("Write rules", &[])}
                        }
                    }
                } else {
                    div { class: "dxf-gs-rules",
                        div { class: "dxf-gs-rules-text",
                            crate::features::markup::Markup { content: rules(), markdown: true, guild_id: None, extra: Vec::new(), mentions: Vec::new() }
                        }
                        button {
                            r#type: "button",
                            class: "dxf-btn-quiet dxf-btn-sm",
                            onclick: move |_| editing_rules.set(true),
                            {icon(super::icons::PENCIL)}
                            {crate::i18n::text("Edit rules", &[])}
                        }
                    }
                }
            }
        }
        div { class: "dxf-kit-card dxf-gs-lockdown",
            Switch {
                label: crate::i18n::text("Lockdown", &[]),
                help: crate::i18n::text("Reject every new join, even with the code. For raids or emergencies.", &[]),
                icon_svg: super::icons::ALERT,
                on: panic_mode(),
                onchange: move |on| panic_mode.set(on),
            }
        }
    }
}

/// The rules are markdown and up to `RULES_MAX_CHARS` long; the three-line
/// field they had cut both short.
#[component]
fn RulesEditor(rules: Signal<String>, on_done: EventHandler<()>) -> Element {
    let mut preview = use_signal(|| false);
    let count = rules().chars().count();
    use_hook(|| {
        document::eval(
            "requestAnimationFrame(()=>{const e=document.getElementById('dxf-gs-rules-input');if(e)e.focus();});",
        );
    });
    rsx! {
        div { class: "dxf-gs-rules-editor",
            div { class: "dxf-gs-rules-tabs",
                button { r#type: "button", class: "dxf-btn-quiet dxf-btn-sm", aria_pressed: "{!preview()}", onclick: move |_| preview.set(false), {crate::i18n::text("Write", &[])} }
                button { r#type: "button", class: "dxf-btn-quiet dxf-btn-sm", aria_pressed: "{preview()}", onclick: move |_| preview.set(true), {crate::i18n::text("Preview", &[])} }
                div { class: "flex-1" }
                button { r#type: "button", class: "dxf-cta dxf-btn-sm", onclick: move |_| on_done.call(()), {crate::i18n::text("Done", &[])} }
            }
            if preview() {
                div { class: "dxf-gs-rules-box",
                    if rules().trim().is_empty() {
                        span { class: "dxf-kit-help", {crate::i18n::text("No rules written yet.", &[])} }
                    } else {
                        crate::features::markup::Markup { content: rules(), markdown: true, guild_id: None, extra: Vec::new(), mentions: Vec::new() }
                    }
                }
            } else {
                textarea {
                    id: "dxf-gs-rules-input",
                    class: "dxf-input dxf-kit-mono dxf-gs-rules-box",
                    aria_label: crate::i18n::text("Rules", &[]),
                    maxlength: form::RULES_MAX_CHARS as i64,
                    placeholder: crate::i18n::text("Rules new members must accept…", &[]),
                    value: "{rules}",
                    oninput: move |e| rules.set(e.value()),
                }
            }
            div { class: "dxf-gs-field-foot",
                span { class: "dxf-kit-help", {crate::i18n::text("Markdown: **bold**, *italic*, # heading, - list, [link](https://…). Saved with Save.", &[])} }
                span { class: "dxf-gs-count", "{count}/{form::RULES_MAX_CHARS}" }
            }
        }
    }
}

/// Picks an image and crops it; the file input stays in the tab order, the label draws it.
#[component]
pub(crate) fn ImagePickButton(
    #[props(into)] label: String,
    shape: crate::features::image_editor::CropShape,
    onpicked: EventHandler<(Option<String>, Option<String>)>,
    #[props(into, default = "dxf-btn-quiet dxf-btn-sm".to_string())] class: String,
    #[props(default)] icon_svg: Option<&'static str>,
) -> Element {
    let mut editing = use_signal(|| None::<String>);
    rsx! {
        if let Some(src) = editing() {
            crate::features::image_editor::ImageEditor {
                src,
                shape,
                on_cancel: move |_| editing.set(None),
                on_apply: move |cropped: String| {
                    editing.set(None);
                    onpicked.call(crate::features::profiles::embed_image(cropped));
                },
            }
        }
        label { class: "{class}",
            if let Some(svg) = icon_svg {
                {icon(svg)}
            }
            "{label}"
            input {
                class: "dxf-kit-file",
                r#type: "file",
                accept: "image/*",
                aria_label: "{label}",
                onchange: move |evt| {
                    let files = evt.files();
                    let onpicked = onpicked;
                    spawn(async move {
                        let Some(file) = files.into_iter().next() else { return };
                        match file.read_bytes().await {
                            Ok(bytes) => {
                                let mime = crate::features::profiles::image_mime(
                                    file.content_type(),
                                );
                                if let Err(msg) =
                                    crate::features::profiles::check_image(&bytes, &mime, shape.input_limit())
                                {
                                    onpicked.call((None, Some(msg)));
                                    return;
                                }
                                editing.set(Some(crate::features::profiles::to_data_url(
                                    &bytes, &mime,
                                )));
                            }
                            Err(_) => {
                                onpicked.call((None, Some("Couldn't read that file.".into())));
                            }
                        }
                    });
                },
            }
        }
    }
}
