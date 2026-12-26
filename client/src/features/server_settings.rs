//! Server Settings: what only the operator changes, for the whole server.
//! A field the launch configuration set is shown and cannot be edited here.

use dioxus::prelude::*;

use super::form_kit::{Card, ChoiceOption, Choices, Stepper, Switch, icon};
use crate::protocol::{
    CleanupScope, ClientMessage, ServerSettings, ServerSettingsView, StorageLevel,
};
use crate::server_settings_form::{self as form, Ask, CLEANUP_AGES, Form, Submit, UnlistedDefault};
use crate::state::{use_app_state, use_gateway};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Identity,
    Guilds,
    Apps,
    Storage,
    Uploads,
}

const MENU: [(&str, &[Tab]); 2] = [
    ("Server", &[Tab::Identity, Tab::Guilds, Tab::Apps]),
    ("Storage", &[Tab::Storage, Tab::Uploads]),
];

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Identity => "Identity",
            Tab::Guilds => "Guilds",
            Tab::Apps => "Apps",
            Tab::Storage => "Storage",
            Tab::Uploads => "Upload sizes",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Tab::Identity => "How people find this server, and what they see before joining.",
            Tab::Guilds => "Who can create guilds here, and where new people arrive.",
            Tab::Apps => "Which apps guilds can install on this server.",
            Tab::Storage => "What this server keeps on disk, and what happens when it fills up.",
            Tab::Uploads => "The largest single upload, the same in every guild.",
        }
    }

    fn icon(self) -> &'static str {
        use super::icons;
        match self {
            Tab::Identity => icons::ID_CARD,
            Tab::Guilds => icons::USERS,
            Tab::Apps => icons::PUZZLE,
            Tab::Storage => icons::SERVER,
            Tab::Uploads => icons::PAPERCLIP,
        }
    }

    /// Whether what this tab edits differs from what the server holds.
    fn unsaved(self, f: &Form, saved: &Form) -> bool {
        match self {
            Tab::Identity => {
                (&f.name, &f.description, f.listed_public, &f.lat, &f.lon)
                    != (
                        &saved.name,
                        &saved.description,
                        saved.listed_public,
                        &saved.lat,
                        &saved.lon,
                    )
            }
            Tab::Guilds => {
                (&f.max_guilds, &f.max_total_guilds, f.operators_only)
                    != (
                        &saved.max_guilds,
                        &saved.max_total_guilds,
                        saved.operators_only,
                    )
            }
            Tab::Apps => false,
            Tab::Storage => {
                (
                    &f.media_mb,
                    &f.file_days,
                    &f.image_days,
                    &f.message_days,
                    f.delete_oldest,
                ) != (
                    &saved.media_mb,
                    &saved.file_days,
                    &saved.image_days,
                    &saved.message_days,
                    saved.delete_oldest,
                )
            }
            Tab::Uploads => {
                (&f.upload_kb, &f.avatar_kb, &f.sticker_kb)
                    != (&saved.upload_kb, &saved.avatar_kb, &saved.sticker_kb)
            }
        }
    }
}

#[component]
pub fn ServerSettingsButton() -> Element {
    let mut state = use_app_state();
    let (shown, level) = {
        let s = state.read();
        (form::shown(&s), s.storage_status.map(|status| status.level))
    };
    if !shown {
        return rsx! {};
    }
    let warn = match level {
        Some(StorageLevel::Full) => Some(("var(--danger)", "Storage is full")),
        Some(StorageLevel::Near) => Some(("var(--warn)", "Storage is almost full")),
        _ => None,
    };
    let label = match warn {
        Some((_, why)) => format!(
            "{}: {}",
            crate::i18n::text("Server settings", &[]),
            crate::i18n::text(why, &[])
        ),
        None => crate::i18n::text("Server settings", &[]),
    };
    rsx! {
        button {
            class: "dxf-workspace-server-settings dxf-only w-8 h-8 flex items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--panel2)] text-[var(--text-muted)] hover:text-[var(--accent-strong)] hover:border-[var(--accent)] transition-colors",
            title: "{label}",
            aria_label: "{label}",
            onclick: move |_| state.write().server_settings_open = true,
            span { class: "block w-4 h-4", dangerous_inner_html: crate::features::icons::SERVER }
            super::owner_badge::OnlyBadge { only: super::owner_badge::Only::ServerOwner, corner: true }
            if let Some((colour, _)) = warn {
                span { style: "position: absolute; left: -3px; bottom: -3px; width: 9px; height: 9px; border-radius: 50%; background-color: {colour};" }
            }
        }
    }
}

#[component]
pub fn ServerSettingsDialog() -> Element {
    let state = use_app_state();
    let open = use_memo(move || {
        let s = state.read();
        s.server_settings_open && form::shown(&s)
    });
    if !open() {
        return rsx! {};
    }
    rsx! { OpenDialog {} }
}

const DIALOG: &str = "dxf-sv-dialog";
const PROMPT: &str = "dxf-sv-prompt";
/// How long "Saving…" waits for the echo before the bar goes back to unsaved.
const SAVE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, Copy, PartialEq)]
enum SavePhase {
    Idle,
    Saving,
    Saved,
}

#[derive(Clone, PartialEq)]
enum Prompt {
    Discard,
    FreeSpace,
    Save(Ask),
}

#[component]
fn OpenDialog() -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    {
        let gateway = gateway.clone();
        use_hook(move || gateway.send(ClientMessage::FetchServerSettings));
    }
    use_hook(|| {
        super::focus::remember_opener();
        super::focus::focus_first(DIALOG);
    });
    use_drop(super::focus::restore_opener);

    let mut tab = use_signal(|| Tab::Identity);
    let mut typed = use_signal(|| None::<Form>);
    let mut held = use_signal(|| None::<ServerSettings>);
    let mut error = use_signal(|| None::<String>);
    let mut phase = use_signal(|| SavePhase::Idle);
    let mut prompt = use_signal(|| None::<Prompt>);

    // A save, or another operator's, starts the form again; a view that only
    // brings new usage keeps what was typed.
    let saved_settings = use_memo(move || {
        state
            .read()
            .server_settings
            .as_ref()
            .map(|v| v.settings.clone())
    });
    use_effect(move || {
        let next = saved_settings();
        if *held.peek() != next {
            typed.set(next.as_ref().map(Form::from));
            error.set(None);
            held.set(next);
        }
    });

    let view = state.read().server_settings.clone();
    let server_name = state.read().server_info.name.clone().unwrap_or_default();
    let ready = view.clone().zip(typed());
    let unsaved: Vec<Tab> = ready.as_ref().map_or_else(Vec::new, |(view, f)| {
        let saved = Form::from(&view.settings);
        MENU.iter()
            .flat_map(|(_, tabs)| tabs.iter().copied())
            .filter(|t| t.unsaved(f, &saved))
            .collect()
    });
    let dirty = !unsaved.is_empty();

    if !dirty && phase() == SavePhase::Saving {
        phase.set(SavePhase::Saved);
        spawn(async move {
            gromi_rt::time::sleep(std::time::Duration::from_secs(2)).await;
            if phase() == SavePhase::Saved {
                phase.set(SavePhase::Idle);
            }
        });
    }

    let dismiss = use_callback(move |()| {
        prompt.set(None);
        super::focus::focus_first(DIALOG);
    });
    let save = use_callback(move |answer: Option<bool>| {
        let Some((view, f)) = state
            .peek()
            .server_settings
            .clone()
            .zip(typed.peek().clone())
        else {
            return;
        };
        match form::submit(&f, &view, answer) {
            Ok(Submit::Ask(ask)) => prompt.set(Some(Prompt::Save(ask))),
            Ok(Submit::Send(message)) => {
                error.set(None);
                if prompt.peek().is_some() {
                    dismiss.call(());
                }
                gateway.send(*message);
                phase.set(SavePhase::Saving);
                spawn(async move {
                    gromi_rt::time::sleep(SAVE_PATIENCE).await;
                    if phase() == SavePhase::Saving {
                        phase.set(SavePhase::Idle);
                    }
                });
            }
            Err(message) => {
                if prompt.peek().is_some() {
                    dismiss.call(());
                }
                error.set(Some(message));
            }
        }
    });
    let close = use_callback(move |()| state.write().server_settings_open = false);
    let try_close = use_callback(move |()| {
        if dirty {
            prompt.set(Some(Prompt::Discard));
        } else {
            close.call(());
        }
    });

    let current = tab();
    let level = view.as_ref().map(form::storage_level);
    let title = crate::i18n::text("Server settings", &[]);
    rsx! {
        div {
            class: "dxf-sheet-backdrop dxf-backdrop-in fixed inset-0 z-[60] flex items-center justify-center bg-black/50",
            onclick: move |_| try_close.call(()),
            super::form_kit::KitStyle {}
            style { {include_str!("../../assets/guild_settings.css")} }
            style { {include_str!("../../assets/server_settings.css")} }
            div {
                id: DIALOG,
                class: "dxf-sheet dxf-modal-in dxf-kit-dialog dxf-gs-dialog dxf-sv-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "dxf-sv-title",
                "data-dxf-steady": "true",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DIALOG) {
                        try_close.call(());
                    }
                },
                super::form_kit::DialogHead {
                    title_id: "dxf-sv-title",
                    title: title.clone(),
                    sub: if server_name.is_empty() { crate::i18n::text("This server", &[]) } else { server_name },
                    picture: rsx! {
                        span { class: "dxf-sv-mark", {icon(super::icons::SERVER)} }
                    },
                    tail: rsx! {
                        span { class: "dxf-kit-chip",
                            span { class: "dxf-sv-owner", {icon(super::icons::CROWN)} }
                            {crate::i18n::text("Server owner only", &[])}
                        }
                    },
                    on_close: move |_| try_close.call(()),
                }
                div { class: "dxf-gs-body",
                    nav { class: "dxf-gs-nav", aria_label: "{title}",
                        for (group, tabs) in MENU {
                            div { key: "{group}", class: "dxf-gs-group",
                                div { class: "dxf-kit-overline dxf-gs-group-title", {crate::i18n::label(group)} }
                                for t in tabs.iter().copied() {
                                    {
                                        let label = crate::i18n::label(t.label()).to_string();
                                        let dot = unsaved.contains(&t);
                                        let full = t == Tab::Storage && level == Some(StorageLevel::Full);
                                        let count = view.as_ref().filter(|_| t == Tab::Storage).map(|v| if full {
                                            crate::i18n::text("FULL", &[])
                                        } else {
                                            format!("{}%", form::percent_used(v))
                                        });
                                        rsx! {
                                            button {
                                                key: "{t:?}",
                                                r#type: "button",
                                                class: "dxf-gs-nav-item",
                                                aria_current: if current == t { "page" } else { "false" },
                                                aria_label: if dot { crate::i18n::text("{0}, unsaved changes", std::slice::from_ref(&label)) } else { label.clone() },
                                                title: "{label}",
                                                onclick: move |_| tab.set(t),
                                                {icon(t.icon())}
                                                span { class: "dxf-gs-nav-label", "{label}" }
                                                if let Some(count) = count {
                                                    span { class: if full { "dxf-gs-nav-count dxf-gs-full" } else { "dxf-gs-nav-count" }, "{count}" }
                                                }
                                                if dot {
                                                    span { class: "dxf-gs-dot", title: crate::i18n::text("Unsaved changes here", &[]) }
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
                                    h3 { class: "dxf-kit-display dxf-gs-tab-title", {crate::i18n::label(current.label())} }
                                    if current == Tab::Apps {
                                        super::form_kit::AtOnceChip {}
                                    }
                                }
                                p { class: "dxf-kit-help", {crate::i18n::label(current.blurb())} }
                            }
                        }
                        div { class: "dxf-gs-scroll",
                            match (current, ready) {
                                (Tab::Apps, _) => rsx! { super::server_apps::ServerAppsPanel {} },
                                (_, None) => rsx! {
                                    p { class: "dxf-kit-help", {crate::i18n::text("Loading…", &[])} }
                                },
                                (Tab::Identity, Some((view, f))) => rsx! { IdentityTab { view, f, typed } },
                                (Tab::Guilds, Some((_, f))) => rsx! { GuildsTab { f, typed } },
                                (Tab::Storage, Some((view, f))) => rsx! {
                                    StorageTab {
                                        view,
                                        f,
                                        typed,
                                        on_free: move |_| prompt.set(Some(Prompt::FreeSpace)),
                                    }
                                },
                                (Tab::Uploads, Some((_, f))) => rsx! { UploadsTab { f, typed } },
                            }
                        }
                        SaveFloat {
                            dirty,
                            phase: phase(),
                            error: error(),
                            unsaved_in: unsaved.iter().map(|t| crate::i18n::label(t.label()).to_string()).collect::<Vec<_>>().join(", "),
                            on_discard: move |_| {
                                typed.set(held.peek().as_ref().map(Form::from));
                                error.set(None);
                            },
                            on_save: move |_| save.call(None),
                        }
                    }
                }
                match prompt() {
                    None => rsx! {},
                    Some(Prompt::Discard) => rsx! {
                        super::form_kit::DiscardPrompt { on_keep: dismiss, on_discard: close }
                    },
                    Some(Prompt::FreeSpace) => rsx! { FreeSpacePrompt { on_done: dismiss } },
                    Some(Prompt::Save(ask)) => rsx! {
                        SavePrompt { ask, on_cancel: dismiss, on_save: move |free| save.call(Some(free)) }
                    },
                }
            }
        }
    }
}

#[component]
fn SaveFloat(
    dirty: bool,
    phase: SavePhase,
    error: Option<String>,
    unsaved_in: String,
    on_discard: EventHandler<()>,
    on_save: EventHandler<()>,
) -> Element {
    if !dirty && phase == SavePhase::Idle {
        return rsx! {};
    }
    rsx! {
        div { class: "dxf-gs-float", role: "status",
            if phase == SavePhase::Saving {
                span { class: "dxf-gs-float-text", {crate::i18n::text("Saving…", &[])} }
            } else if dirty {
                span { class: "dxf-gs-dot" }
                span { class: "dxf-gs-float-text",
                    if let Some(e) = error {
                        span { class: "dxf-kit-error", {crate::i18n::message(&e)} }
                    } else {
                        {crate::i18n::text("Unsaved changes in {0}", &[unsaved_in])}
                    }
                }
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet",
                    onclick: move |_| on_discard.call(()),
                    {crate::i18n::text("Discard", &[])}
                }
                button {
                    r#type: "button",
                    class: "dxf-cta",
                    onclick: move |_| on_save.call(()),
                    {icon(super::icons::CHECK)}
                    {crate::i18n::text("Save changes", &[])}
                }
            } else {
                span { class: "dxf-gs-saved", {icon(super::icons::CHECK)} }
                span { class: "dxf-gs-float-text", {crate::i18n::text("Saved.", &[])} }
            }
        }
    }
}

fn edit(mut typed: Signal<Option<Form>>, change: impl FnOnce(&mut Form)) {
    if let Some(f) = typed.write().as_mut() {
        change(f);
    }
}

#[component]
fn Pinned(hint: String) -> Element {
    rsx! {
        span { class: "dxf-sv-pin", {icon(super::icons::LOCK)} "{hint}" }
    }
}

/// One setting on a line: its name and what it does, then the control.
#[component]
fn Line(
    title: String,
    #[props(default)] help: String,
    #[props(default)] ruled: bool,
    children: Element,
) -> Element {
    rsx! {
        div { class: if ruled { "dxf-sv-line dxf-sv-ruled" } else { "dxf-sv-line" },
            div { class: "dxf-sv-line-text",
                span { class: "dxf-kit-label", "{title}" }
                if !help.is_empty() {
                    span { class: "dxf-kit-help", "{help}" }
                }
            }
            {children}
        }
    }
}

/// A `Stepper` over text, so a number half typed is neither clamped nor lost.
#[component]
fn NumberField(
    value: String,
    min: u64,
    max: u64,
    #[props(default = 1)] step: u64,
    label: String,
    suffix: String,
    #[props(default)] disabled: bool,
    onset: EventHandler<String>,
) -> Element {
    let shown = if value == form::UNSET {
        String::new()
    } else {
        value.clone()
    };
    let number = value.trim().parse::<u64>().unwrap_or(min);
    let down = (number.saturating_sub(1) / step * step).clamp(min, max);
    let up = ((number / step).saturating_add(1).saturating_mul(step)).clamp(min, max);
    rsx! {
        div { class: "dxf-kit-stepper",
            button {
                r#type: "button",
                class: "dxf-kit-step",
                aria_label: crate::i18n::text("Less", &[]),
                disabled: disabled || number <= min,
                onclick: move |_| onset.call(down.to_string()),
                {icon(super::icons::MINUS)}
            }
            input {
                class: "dxf-kit-step-value dxf-kit-mono dxf-sv-wide",
                r#type: "text",
                inputmode: "numeric",
                aria_label: "{label}",
                disabled,
                value: "{shown}",
                oninput: move |e| {
                    let typed = e.value();
                    onset.call(if typed.trim().is_empty() { form::UNSET.to_string() } else { typed });
                },
            }
            button {
                r#type: "button",
                class: "dxf-kit-step",
                aria_label: crate::i18n::text("More", &[]),
                disabled: disabled || number >= max,
                onclick: move |_| onset.call(up.to_string()),
                {icon(super::icons::PLUS)}
            }
            span { class: "dxf-kit-step-suffix", "{suffix}" }
        }
    }
}

/// No limit, or a number starting at `start`: blank is no limit, as the form keeps it.
#[component]
fn Limited(
    label: String,
    value: String,
    off: String,
    on: String,
    start: u64,
    max: u64,
    suffix: String,
    onset: EventHandler<String>,
) -> Element {
    let limited = !value.is_empty();
    rsx! {
        div { class: "dxf-sv-pick", role: "group", aria_label: "{label}",
            button {
                r#type: "button",
                class: "dxf-btn-quiet dxf-btn-sm",
                aria_pressed: "{!limited}",
                onclick: move |_| onset.call(String::new()),
                "{off}"
            }
            button {
                r#type: "button",
                class: "dxf-btn-quiet dxf-btn-sm",
                aria_pressed: "{limited}",
                onclick: move |_| if !limited { onset.call(start.to_string()) },
                "{on}"
            }
        }
        if limited {
            NumberField { value: value.clone(), min: 1, max, label: label.clone(), suffix, onset }
        }
    }
}

#[component]
fn IdentityTab(view: ServerSettingsView, f: Form, typed: Signal<Option<Form>>) -> Element {
    let pinned = view.pinned.clone();
    let pin_hint = form::pin_hint(view.source);
    rsx! {
        if !view.publishes {
            div { class: "dxf-gs-warn dxf-sv-banner",
                {icon(super::icons::INFO)}
                span { class: "dxf-gs-warn-text",
                    {crate::i18n::text("This server is not published on a Signpost, so the name only labels it in members' server list.", &[])}
                }
            }
        }
        Card {
            icon_svg: super::icons::ID_CARD,
            title: crate::i18n::text("Name and description", &[]),
            div { class: "dxf-kit-field",
                label { class: "dxf-kit-label", r#for: "dxf-sv-name", {crate::i18n::text("Server name", &[])} }
                input {
                    id: "dxf-sv-name",
                    class: "dxf-input",
                    value: "{f.name}",
                    disabled: pinned.name,
                    oninput: move |e| edit(typed, |f| f.name = e.value()),
                }
                if pinned.name {
                    Pinned { hint: pin_hint.clone() }
                } else {
                    p { class: "dxf-kit-help", {crate::i18n::text("What friends type to find it, and what the server list calls it. Blank asks the Signpost for a random code.", &[])} }
                }
            }
            div { class: "dxf-kit-field",
                label { class: "dxf-kit-label", r#for: "dxf-sv-description", {crate::i18n::text("Description", &[])} }
                input {
                    id: "dxf-sv-description",
                    class: "dxf-input",
                    value: "{f.description}",
                    placeholder: crate::i18n::text("What is this server about?", &[]),
                    disabled: pinned.description,
                    oninput: move |e| edit(typed, |f| f.description = e.value()),
                }
                if pinned.description {
                    Pinned { hint: pin_hint.clone() }
                } else {
                    p { class: "dxf-kit-help", {crate::i18n::text("One line shown beside the name.", &[])} }
                }
            }
        }
        Card {
            icon_svg: super::icons::GLOBE,
            title: crate::i18n::text("Being found", &[]),
            Switch {
                label: crate::i18n::text("List it in the public directory", &[]),
                help: crate::i18n::text("Otherwise only someone who knows the name or code finds it.", &[]),
                icon_svg: super::icons::LIST,
                on: f.listed_public,
                disabled: pinned.listed_public,
                onchange: move |on| edit(typed, |f| f.listed_public = on),
            }
            if pinned.listed_public {
                Pinned { hint: pin_hint.clone() }
            }
            div { class: "dxf-kit-field",
                span { class: "dxf-kit-label", {crate::i18n::text("Location on the globe", &[])} }
                div { class: "dxf-kit-pair",
                    input {
                        class: "dxf-input",
                        aria_label: crate::i18n::text("Latitude", &[]),
                        placeholder: crate::i18n::text("Latitude", &[]),
                        value: "{f.lat}",
                        disabled: pinned.location,
                        oninput: move |e| edit(typed, |f| f.lat = e.value()),
                    }
                    input {
                        class: "dxf-input",
                        aria_label: crate::i18n::text("Longitude", &[]),
                        placeholder: crate::i18n::text("Longitude", &[]),
                        value: "{f.lon}",
                        disabled: pinned.location,
                        oninput: move |e| edit(typed, |f| f.lon = e.value()),
                    }
                }
                if pinned.location {
                    Pinned { hint: pin_hint.clone() }
                } else {
                    p { class: "dxf-kit-help", {crate::i18n::text("You choose it, and it is rounded to a tenth of a degree. Leave both blank to stay off the globe.", &[])} }
                }
            }
        }
    }
}

#[component]
fn GuildsTab(f: Form, typed: Signal<Option<Form>>) -> Element {
    rsx! {
        Card {
            icon_svg: super::icons::PLUS,
            title: crate::i18n::text("Who can create guilds", &[]),
            sub: crate::i18n::text("Guilds that already exist stay.", &[]),
            Choices {
                label: crate::i18n::text("Who can create guilds", &[]),
                options: vec![
                    ChoiceOption {
                        icon: super::icons::USERS,
                        title: crate::i18n::text("Anyone on this server", &[]),
                        help: crate::i18n::text("Every member can start a guild of their own.", &[]),
                    },
                    ChoiceOption {
                        icon: super::icons::CROWN,
                        title: crate::i18n::text("Only the server owner", &[]),
                        help: crate::i18n::text("Nobody else can create one.", &[]),
                    },
                ],
                selected: usize::from(f.operators_only),
                onpick: move |i| edit(typed, |f| f.operators_only = i == 1),
            }
        }
        Card {
            icon_svg: super::icons::HASH,
            title: crate::i18n::text("How many", &[]),
            sub: crate::i18n::text("Lowering these never removes a guild.", &[]),
            Line { title: crate::i18n::text("Guilds one person can own", &[]),
                NumberField {
                    value: f.max_guilds.clone(),
                    min: 1,
                    max: u64::from(crate::protocol::MAX_GUILDS_PER_OWNER_CEILING),
                    label: crate::i18n::text("Guilds one person can own", &[]),
                    suffix: crate::i18n::text("guilds", &[]),
                    onset: move |v| edit(typed, |f| f.max_guilds = v),
                }
            }
            Line {
                title: crate::i18n::text("Guilds on this server", &[]),
                help: crate::i18n::text("Counts every guild, the Lobby too.", &[]),
                Limited {
                    label: crate::i18n::text("Guilds on this server", &[]),
                    value: f.max_total_guilds.clone(),
                    off: crate::i18n::text("No limit", &[]),
                    on: crate::i18n::text("Up to", &[]),
                    start: 100,
                    max: u64::from(crate::protocol::MAX_GUILDS_CEILING),
                    suffix: crate::i18n::text("guilds", &[]),
                    onset: move |v| edit(typed, |f| f.max_total_guilds = v),
                }
            }
        }
        DefaultGuildCard {}
    }
}

/// Applied at once, like the guild menu's own toggle: it is its own command.
#[component]
fn DefaultGuildCard() -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let (current, public, unlisted) = {
        let s = state.read();
        let public = form::public_guilds(&s);
        let unlisted = form::unlisted_default(&s.guilds, s.default_guild);
        (s.default_guild, public, unlisted)
    };
    let selected = current.map(|id| id.to_string()).unwrap_or_default();
    rsx! {
        Card {
            icon_svg: super::icons::HOME,
            title: crate::i18n::text("Where newcomers land", &[]),
            sub: crate::i18n::text("Public guilds you belong to.", &[]),
            at_once: true,
            select {
                class: "dxf-input",
                aria_label: crate::i18n::text("Where newcomers land", &[]),
                value: "{selected}",
                onchange: move |e| {
                    let guild_id = e.value().parse().ok();
                    gateway.send(ClientMessage::SetDefaultGuild { guild_id });
                },
                option { value: "", selected: current.is_none(), {crate::i18n::text("The system guilds", &[])} }
                for (id, name) in public {
                    option { key: "{id}", value: "{id}", selected: current == Some(id), "{name}" }
                }
                if let (Some(id), Some(unlisted)) = (current, unlisted.clone()) {
                    option { key: "{id}", value: "{id}", selected: true, {unlisted.label()} }
                }
            }
            if matches!(unlisted, Some(UnlistedDefault::Private(_))) {
                div { class: "dxf-gs-warn",
                    {icon(super::icons::ALERT)}
                    span { class: "dxf-gs-warn-text",
                        {crate::i18n::text("This guild is private, so newcomers join no guild. They can still browse public guilds, or create one if this server lets them.", &[])}
                    }
                }
            }
        }
    }
}

const PART_COLOURS: [&str; 6] = [
    "var(--accent)",
    "var(--violet)",
    "var(--amber)",
    "var(--success)",
    "var(--text-dim)",
    "var(--border-strong)",
];

#[component]
fn StorageTab(
    view: ServerSettingsView,
    f: Form,
    typed: Signal<Option<Form>>,
    on_free: EventHandler<()>,
) -> Element {
    let state = use_app_state();
    let used = view.usage.total();
    let limit = view.settings.media_max_bytes;
    let full = form::storage_level(&view) == StorageLevel::Full;
    let (used_text, limit_text) = (form::size(used), form::size(limit));
    let freed = state
        .read()
        .storage_cleanup
        .filter(|c| c.done)
        .map(|c| form::size(c.totals.image_bytes + c.totals.file_bytes));
    let days = crate::i18n::text("days", &[]);
    let free_button = rsx! {
        button {
            r#type: "button",
            class: if full { "dxf-btn-danger" } else { "dxf-btn-quiet" },
            onclick: move |_| on_free.call(()),
            {icon(super::icons::TRASH)}
            {crate::i18n::text("Free up space", &[])}
        }
    };
    rsx! {
        if full {
            div { class: "dxf-gs-banner-full", role: "alert",
                {icon(super::icons::ALERT)}
                span { class: "dxf-gs-warn-text",
                    strong { {crate::i18n::text("Storage is full.", &[])} }
                    " "
                    {crate::i18n::text("New chat pictures and files are being refused. Free up space or raise the limit.", &[])}
                }
            }
        }
        Card { icon_svg: super::icons::SERVER, title: crate::i18n::text("Space used", &[]), tail: free_button,
            div { class: "dxf-sv-used", "data-full": "{full}",
                span { class: "dxf-kit-display", "{used_text}" }
                span { class: "dxf-kit-help", {crate::i18n::text("of {0} used", std::slice::from_ref(&limit_text))} }
            }
            div {
                class: "dxf-sv-bar",
                role: "img",
                aria_label: crate::i18n::text("{0} of {1} used", &[used_text.clone(), limit_text.clone()]),
                for (i, (label, bytes)) in form::storage_parts(&view.usage).into_iter().enumerate().filter(|(_, (_, bytes))| *bytes > 0) {
                    span { key: "{label}", style: "width: {form::share(bytes, limit.max(used)):.2}%; background-color: {PART_COLOURS[i]};" }
                }
            }
            ul { class: "dxf-sv-parts",
                for (i, (label, bytes)) in form::storage_parts(&view.usage).into_iter().enumerate() {
                    li { key: "{label}",
                        i { class: "dxf-sv-swatch", style: "background-color: {PART_COLOURS[i]};" }
                        {crate::i18n::label(label)}
                        b { {form::size(bytes)} }
                    }
                }
            }
            if let Some(freed) = freed {
                p { class: "dxf-kit-help", role: "status", {crate::i18n::text("{0} freed.", &[freed])} }
            }
            Line {
                title: crate::i18n::text("Storage limit", &[]),
                help: crate::i18n::text("The most this server keeps on disk.", &[]),
                ruled: true,
                NumberField {
                    value: f.media_mb.clone(),
                    min: crate::protocol::MIN_MEDIA_MAX_BYTES / form::MIB,
                    max: form::MAX_MEDIA_MB,
                    step: 256,
                    label: crate::i18n::text("Storage limit in MB", &[]),
                    suffix: "MB",
                    disabled: view.pinned.media_max_bytes,
                    onset: move |v| edit(typed, |f| f.media_mb = v),
                }
            }
            if view.pinned.media_max_bytes {
                Pinned { hint: form::pin_hint(view.source) }
            }
        }
        Card {
            icon_svg: super::icons::ALERT,
            title: crate::i18n::text("When storage is full", &[]),
            sub: crate::i18n::text("Avatars, emojis and sounds keep working, and pinned messages are never touched.", &[]),
            Choices {
                label: crate::i18n::text("When storage is full", &[]),
                options: vec![
                    ChoiceOption {
                        icon: super::icons::PAUSE,
                        title: crate::i18n::text("Refuse new pictures and files", &[]),
                        help: crate::i18n::text("Until you free up space or raise the limit. Nothing is deleted.", &[]),
                    },
                    ChoiceOption {
                        icon: super::icons::REFRESH,
                        title: crate::i18n::text("Delete the oldest to make room", &[]),
                        help: crate::i18n::text("The oldest chat pictures and files go first. Their messages stay.", &[]),
                    },
                ],
                selected: usize::from(f.delete_oldest),
                onpick: move |i| edit(typed, |f| f.delete_oldest = i == 1),
            }
        }
        Card {
            icon_svg: super::icons::CLOCK,
            title: crate::i18n::text("How long things are kept", &[]),
            sub: crate::i18n::text("Applies to every guild, including what is already stored.", &[]),
            Line {
                title: crate::i18n::text("Chat pictures", &[]),
                help: crate::i18n::text("The message stays, marked \"Picture removed\".", &[]),
                Limited {
                    label: crate::i18n::text("Chat pictures", &[]),
                    value: f.image_days.clone(),
                    off: crate::i18n::text("Forever", &[]),
                    on: crate::i18n::text("Delete after", &[]),
                    start: 365,
                    max: u64::from(crate::protocol::MAX_MESSAGE_RETENTION_DAYS),
                    suffix: days.clone(),
                    onset: move |v| edit(typed, |f| f.image_days = v),
                }
            }
            Line {
                title: crate::i18n::text("Chat files", &[]),
                help: crate::i18n::text("The message stays, marked \"File expired\".", &[]),
                NumberField {
                    value: f.file_days.clone(),
                    min: 1,
                    max: u64::from(crate::protocol::MAX_FILE_RETENTION_DAYS),
                    label: crate::i18n::text("Days to keep chat files", &[]),
                    suffix: days.clone(),
                    onset: move |v| edit(typed, |f| f.file_days = v),
                }
            }
            Line {
                title: crate::i18n::text("Messages", &[]),
                help: crate::i18n::text("Deleted with everything in them.", &[]),
                Limited {
                    label: crate::i18n::text("Messages", &[]),
                    value: f.message_days.clone(),
                    off: crate::i18n::text("Forever", &[]),
                    on: crate::i18n::text("Delete after", &[]),
                    start: 365,
                    max: u64::from(crate::protocol::MAX_MESSAGE_RETENTION_DAYS),
                    suffix: days,
                    onset: move |v| edit(typed, |f| f.message_days = v),
                }
            }
        }
    }
}

#[component]
fn UploadsTab(f: Form, typed: Signal<Option<Form>>) -> Element {
    let row = |title: String, help: String, kb: String, set: fn(&mut Form, String)| {
        let whole = form::upload_mb(&kb);
        let help = match form::odd_size(&kb) {
            Some(exact) => {
                let now = crate::i18n::text("Now {0} MB.", &[exact]);
                if help.is_empty() {
                    now
                } else {
                    format!("{now} {help}")
                }
            }
            None => help,
        };
        rsx! {
            Line { title: title.clone(), help,
                Stepper {
                    value: whole,
                    min: 1,
                    max: form::MAX_UPLOAD_MB,
                    label: title,
                    suffix: "MB",
                    onset: move |mb: u64| edit(typed, |f| set(f, (mb * 1000).to_string())),
                }
            }
        }
    };
    rsx! {
        Card {
            icon_svg: super::icons::PAPERCLIP,
            title: crate::i18n::text("Largest upload", &[]),
            sub: crate::i18n::text("Up to 10 MB each. Changes apply to new uploads.", &[]),
            {row(crate::i18n::text("Chat pictures and files", &[]), String::new(), f.upload_kb.clone(), |f, v| f.upload_kb = v)}
            {row(
                crate::i18n::text("Guild icons, banners and event covers", &[]),
                crate::i18n::text("Personal avatars and banners are always limited to 2 MB.", &[]),
                f.avatar_kb.clone(),
                |f, v| f.avatar_kb = v,
            )}
            {row(
                crate::i18n::text("Stickers", &[]),
                crate::i18n::text("Emojis are always limited to 256 KB.", &[]),
                f.sticker_kb.clone(),
                |f, v| f.sticker_kb = v,
            )}
        }
    }
}

/// A question over the dialog with controls of its own.
#[component]
fn AskBox(title: String, help: String, on_cancel: EventHandler<()>, children: Element) -> Element {
    use_hook(|| super::focus::focus_first(PROMPT));
    rsx! {
        div {
            class: "dxf-kit-discard-backdrop",
            onclick: move |e| { e.stop_propagation(); on_cancel.call(()); },
            div {
                id: PROMPT,
                class: "dxf-kit-discard dxf-sv-ask",
                role: "alertdialog",
                aria_modal: "true",
                aria_label: "{title}",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, PROMPT) {
                        on_cancel.call(());
                    }
                },
                div { class: "dxf-sv-ask-head",
                    h3 { class: "dxf-kit-display dxf-kit-discard-title", "{title}" }
                    if !help.is_empty() {
                        p { class: "dxf-kit-help", "{help}" }
                    }
                }
                {children}
            }
        }
    }
}

#[component]
fn FreeSpacePrompt(on_done: EventHandler<()>) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let mut age = use_signal(|| 1usize);
    let mut pictures = use_signal(|| true);
    let mut files = use_signal(|| true);
    let mut sent = use_signal(|| false);
    let used = state
        .read()
        .server_settings
        .as_ref()
        .map_or(0, |v| v.usage.total());
    let scope = use_memo(move || {
        let days = Some(CLEANUP_AGES[age()].0);
        CleanupScope {
            image_days: days,
            file_days: days,
        }
    });
    {
        let gateway = gateway.clone();
        use_effect(move || {
            let scope = scope();
            state.write().storage_cleanup = None;
            gateway.send(ClientMessage::PreviewStorageCleanup { scope });
        });
    }
    use_effect(move || {
        let done = state.read().storage_cleanup.is_some_and(|c| c.done);
        if done && *sent.peek() {
            on_done.call(());
        }
    });
    let found = state
        .read()
        .storage_cleanup
        .filter(|c| !c.done && c.scope == scope())
        .map(|c| c.totals);
    let counting = || crate::i18n::text("Counting…", &[]);
    let line = |n: u32, bytes: u64, text: &str| {
        crate::i18n::text(text, &[n.to_string(), form::size(bytes)])
    };
    let picked = found.map(|t| {
        (if pictures() { t.image_bytes } else { 0 }) + (if files() { t.file_bytes } else { 0 })
    });
    let nothing =
        found.is_none_or(|t| (!pictures() || t.images == 0) && (!files() || t.files == 0));
    let delete = move |_| {
        if sent() {
            return;
        }
        sent.set(true);
        let days = Some(CLEANUP_AGES[age()].0);
        gateway.send(ClientMessage::FreeStorage {
            scope: CleanupScope {
                image_days: days.filter(|_| pictures()),
                file_days: days.filter(|_| files()),
            },
        });
        spawn(async move {
            gromi_rt::time::sleep(SAVE_PATIENCE).await;
            sent.set(false);
        });
    };
    rsx! {
        AskBox {
            title: crate::i18n::text("Free up space", &[]),
            help: crate::i18n::text("Deletes from every guild on this server, right away.", &[]),
            on_cancel: on_done,
            div { class: "dxf-kit-field",
                span { class: "dxf-kit-label", {crate::i18n::text("Older than", &[])} }
                div { class: "dxf-sv-pick", role: "group", aria_label: crate::i18n::text("Older than", &[]),
                    for (i, (_, label)) in CLEANUP_AGES.into_iter().enumerate() {
                        button {
                            key: "{label}",
                            r#type: "button",
                            class: "dxf-btn-quiet",
                            aria_pressed: "{age() == i}",
                            disabled: sent(),
                            onclick: move |_| age.set(i),
                            {crate::i18n::label(label)}
                        }
                    }
                }
            }
            div { class: "dxf-kit-field",
                span { class: "dxf-kit-label", {crate::i18n::text("What to delete", &[])} }
                Switch {
                    label: crate::i18n::text("Chat pictures", &[]),
                    help: found.map_or_else(counting, |t| line(t.images, t.image_bytes, "{0} pictures, {1}")),
                    icon_svg: super::icons::IMAGE,
                    on: pictures(),
                    onchange: move |on| pictures.set(on),
                }
                Switch {
                    label: crate::i18n::text("Chat files", &[]),
                    help: found.map_or_else(counting, |t| line(t.files, t.file_bytes, "{0} files, {1}")),
                    icon_svg: super::icons::PAPERCLIP,
                    on: files(),
                    onchange: move |on| files.set(on),
                }
            }
            div { class: "dxf-sv-result", role: "status",
                if let Some(bytes) = picked {
                    span { class: "dxf-kit-display", {form::size(bytes)} }
                    span { class: "dxf-kit-help",
                        {crate::i18n::text("freed, leaving {0} in use", &[form::size(used.saturating_sub(bytes))])}
                    }
                } else {
                    span { class: "dxf-kit-help", {counting()} }
                }
            }
            p { class: "dxf-kit-help",
                {crate::i18n::text("Message text stays, and pinned messages keep their pictures and files. This can't be undone.", &[])}
            }
            div { class: "dxf-kit-discard-actions",
                button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| on_done.call(()),
                    {crate::i18n::text("Cancel", &[])}
                }
                button {
                    r#type: "button",
                    class: "dxf-btn-danger dxf-btn-lg",
                    disabled: nothing || sent(),
                    onclick: delete,
                    if sent() {
                        {crate::i18n::text("Deleting…", &[])}
                    } else {
                        {crate::i18n::text("Delete {0}", &[form::size(picked.unwrap_or(0))])}
                    }
                }
            }
        }
    }
}

/// What a save deletes, asked before it is sent.
#[component]
fn SavePrompt(ask: Ask, on_cancel: EventHandler<()>, on_save: EventHandler<bool>) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let mut free = use_signal(|| false);
    let expiry = ask.expiry;
    use_hook(move || {
        if let Some(scope) = expiry {
            state.write().storage_cleanup = None;
            gateway.send(ClientMessage::PreviewStorageCleanup { scope });
        }
    });
    let expiring = expiry.map(|scope| {
        state
            .read()
            .storage_cleanup
            .filter(|c| !c.done && c.scope == scope)
            .map(|c| c.totals)
    });
    let deletes = ask.deletes(free());
    let (title, help) = ask.words();
    rsx! {
        AskBox { title, help, on_cancel,
            if let Some(over) = ask.over.as_ref().filter(|o| !o.always_frees) {
                Choices {
                    label: crate::i18n::text("What to do about it", &[]),
                    columns: 1,
                    options: vec![
                        ChoiceOption {
                            icon: super::icons::TRASH,
                            title: crate::i18n::text("Free {0} now", &[form::size(over.frees)]),
                            help: crate::i18n::text("Deletes the oldest chat pictures and files first. This can't be undone.", &[]),
                        },
                        ChoiceOption {
                            icon: super::icons::PAUSE,
                            title: crate::i18n::text("Keep everything", &[]),
                            help: crate::i18n::text("New pictures and files are refused until this server is under {0}.", &[form::size(over.limit)]),
                        },
                    ],
                    selected: usize::from(!free()),
                    onpick: move |i| free.set(i == 0),
                }
            }
            if let Some(found) = expiring {
                div { class: "dxf-sv-result", role: "status",
                    match found {
                        None => rsx! { span { class: "dxf-kit-help", {crate::i18n::text("Counting…", &[])} } },
                        Some(t) if t.images + t.files == 0 => rsx! {
                            span { class: "dxf-kit-help", {crate::i18n::text("No picture or file stored now is that old.", &[])} }
                        },
                        Some(t) => rsx! {
                            span { class: "dxf-kit-display", {form::size(t.image_bytes + t.file_bytes)} }
                            span { class: "dxf-kit-help",
                                {crate::i18n::text("deleted now: {0} pictures and {1} files", &[t.images.to_string(), t.files.to_string()])}
                            }
                        },
                    }
                }
            }
            if let Some(days) = ask.history {
                p { class: "dxf-gs-confirm-text",
                    {crate::i18n::text("Messages older than {0} days will be deleted in every guild. This can't be undone.", &[days.to_string()])}
                }
            }
            div { class: "dxf-kit-discard-actions",
                button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| on_cancel.call(()),
                    {crate::i18n::text("Cancel", &[])}
                }
                button {
                    r#type: "button",
                    class: if deletes { "dxf-btn-danger dxf-btn-lg" } else { "dxf-cta dxf-btn-lg" },
                    disabled: matches!(expiring, Some(None)),
                    onclick: move |_| on_save.call(free()),
                    if deletes {
                        {crate::i18n::text("Delete and save", &[])}
                    } else {
                        {crate::i18n::text("Save limit", &[])}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{CleanupTotals, LaunchSource, StorageUsage};
    use dioxus::core::{AttributeValue, Mutation};

    const MB: u64 = 1024 * 1024;

    fn view(used: u64) -> ServerSettingsView {
        ServerSettingsView {
            settings: ServerSettings {
                media_max_bytes: 512 * MB,
                ..Default::default()
            },
            pinned: Default::default(),
            source: LaunchSource::Config,
            publishes: true,
            usage: StorageUsage {
                images: used,
                ..Default::default()
            },
        }
    }

    /// Every text and label a component draws, one per line.
    fn drawn(root: fn() -> Element) -> String {
        dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
        let mut dom = VirtualDom::new(root);
        let edits = dom.rebuild_to_vec().edits;
        crate::render_check::Checked::render_checked(&mut dom);
        edits
            .into_iter()
            .filter_map(|edit| match edit {
                Mutation::CreateTextNode { value, .. } => Some(value),
                Mutation::SetAttribute {
                    value: AttributeValue::Text(value),
                    ..
                } => Some(value),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn context(used: u64) {
        let state = provide_context(use_signal(crate::state::AppState::empty));
        provide_context(crate::state::GatewayTx(
            tokio::sync::mpsc::unbounded_channel().0,
        ));
        let mut state = state;
        use_hook(move || {
            let mut s = state.write();
            s.server_settings = Some(view(used));
            s.storage_cleanup = Some(crate::state::StorageCleanup {
                scope: CleanupScope {
                    image_days: Some(CLEANUP_AGES[1].0),
                    file_days: Some(CLEANUP_AGES[1].0),
                },
                totals: CleanupTotals {
                    images: 3,
                    image_bytes: 6 * MB,
                    ..Default::default()
                },
                done: false,
            });
        });
    }

    #[test]
    fn a_full_server_says_so_and_offers_a_way_out() {
        fn root() -> Element {
            context(512 * MB);
            let view = view(512 * MB);
            let typed = use_signal(|| None::<Form>);
            let f = Form::from(&view.settings);
            rsx! { StorageTab { view, f, typed, on_free: |_| {} } }
        }
        let drawn = drawn(root);
        for text in [
            "New chat pictures and files are being refused. Free up space or raise the limit.",
            "Free up space",
            "Delete the oldest to make room",
        ] {
            assert!(drawn.contains(text), "{text:?} not in {drawn}");
        }
    }

    #[test]
    fn a_limit_under_what_is_stored_offers_both_answers() {
        fn root() -> Element {
            context(500 * MB);
            let view = view(500 * MB);
            let mut f = Form::from(&view.settings);
            f.media_mb = "256".into();
            let Ok(Submit::Ask(ask)) = form::submit(&f, &view, None) else {
                panic!("a lower limit did not ask");
            };
            rsx! { SavePrompt { ask, on_cancel: |_| {}, on_save: |_| {} } }
        }
        let drawn = drawn(root);
        assert!(drawn.contains("is less than what's stored"), "{drawn}");
        assert!(drawn.contains("Keep everything"), "{drawn}");
    }

    #[test]
    fn every_other_tab_draws() {
        fn root() -> Element {
            context(MB);
            let view = view(MB);
            let typed = use_signal(|| None::<Form>);
            let f = Form::from(&view.settings);
            rsx! {
                IdentityTab { view, f: f.clone(), typed }
                GuildsTab { f: f.clone(), typed }
                UploadsTab { f, typed }
                FreeSpacePrompt { on_done: |_| {} }
            }
        }
        let drawn = drawn(root);
        for text in [
            "Name and description",
            "Only the server owner",
            "Guild icons, banners and event covers",
            "Older than",
        ] {
            assert!(drawn.contains(text), "{text:?} not in {drawn}");
        }
    }
}
