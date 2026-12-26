//! The parts the Agents, Edit profile, Guild settings and New sticker dialogs are built from: a
//! header, sections and cards, switches, choice cards, steppers, a profile card
//! preview and a pinned Cancel / Save bar. Styled by
//! `assets/form_kit.css`, which `KitStyle` mounts.

use dioxus::prelude::*;

pub(crate) fn icon(svg: &'static str) -> Element {
    rsx! { span { class: "dxf-ico", aria_hidden: "true", dangerous_inner_html: svg } }
}

#[component]
pub(crate) fn KitStyle() -> Element {
    rsx! { style { {include_str!("../../assets/form_kit.css")} } }
}

#[component]
pub(crate) fn DialogHead(
    #[props(into)] title_id: String,
    #[props(into)] title: String,
    #[props(into)] sub: String,
    picture: Element,
    /// Between the title and Close.
    #[props(default)]
    tail: Option<Element>,
    #[props(default)] on_back: Option<EventHandler<()>>,
    on_close: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "dxf-sheet-heading dxf-kit-head",
            if let Some(back) = on_back {
                button {
                    r#type: "button",
                    class: "dxf-kit-icon-btn dxf-kit-back",
                    aria_label: crate::i18n::text("Back", &[]),
                    onclick: move |_| back.call(()),
                    {icon(super::icons::ARROW_LEFT)}
                }
            }
            {picture}
            div { class: "dxf-kit-head-text",
                h2 { id: "{title_id}", class: "dxf-kit-display dxf-kit-title", "{title}" }
                span { class: "dxf-kit-sub", "{sub}" }
            }
            if let Some(tail) = tail {
                {tail}
            }
            button {
                r#type: "button",
                class: "dxf-kit-icon-btn",
                aria_label: crate::i18n::text("Close", &[]),
                onclick: move |_| on_close.call(()),
                {icon(super::icons::CLOSE)}
            }
        }
    }
}

#[component]
pub(crate) fn Section(
    icon_svg: &'static str,
    #[props(into)] title: String,
    #[props(into)] sub: String,
    children: Element,
) -> Element {
    rsx! {
        section { class: "dxf-kit-section", aria_label: "{title}",
            div { class: "dxf-kit-section-head",
                span { class: "dxf-kit-section-icon", {icon(icon_svg)} }
                div { class: "dxf-kit-section-text",
                    h4 { class: "dxf-kit-display dxf-kit-section-title", "{title}" }
                    p { class: "dxf-kit-section-sub", "{sub}" }
                }
            }
            {children}
        }
    }
}

#[component]
pub(crate) fn Switch(
    #[props(into)] label: String,
    #[props(into)] help: String,
    #[props(default)] icon_svg: Option<&'static str>,
    on: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "dxf-kit-switch-row",
            role: "switch",
            aria_checked: "{on}",
            disabled,
            onclick: move |_| onchange.call(!on),
            if let Some(svg) = icon_svg {
                span { class: "dxf-kit-switch-icon", {icon(svg)} }
            }
            span { class: "dxf-kit-switch-text",
                strong { "{label}" }
                span { class: "dxf-kit-help", "{help}" }
            }
            span { class: "dxf-kit-switch", aria_hidden: "true" }
        }
    }
}

/// The pinned footer. The hint is replaced by the error while there is one.
#[component]
pub(crate) fn SaveBar(
    hint: Option<String>,
    error: Option<String>,
    #[props(into)] save_label: String,
    #[props(default = super::icons::CHECK)] save_icon: &'static str,
    save_disabled: bool,
    on_cancel: EventHandler<()>,
    on_save: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "dxf-kit-bar",
            span { class: "dxf-kit-bar-hint", role: "status",
                if let Some(e) = error {
                    span { class: "dxf-kit-error", "{e}" }
                } else if let Some(h) = hint {
                    "{h}"
                }
            }
            button {
                r#type: "button",
                class: "dxf-btn-quiet dxf-btn-lg",
                aria_label: crate::i18n::text("Cancel", &[]),
                onclick: move |_| on_cancel.call(()),
                {crate::i18n::text("Cancel", &[])}
            }
            button {
                r#type: "button",
                class: "dxf-cta dxf-btn-lg",
                aria_label: "{save_label}",
                disabled: save_disabled,
                onclick: move |_| on_save.call(()),
                {icon(save_icon)}
                "{save_label}"
            }
        }
    }
}

/// A profile card as others will see it: banner, picture over it, the name with its
/// badges, then whatever the caller puts below.
#[component]
pub(crate) fn ProfilePreview(
    #[props(into)] banner_style: String,
    picture: Element,
    #[props(into)] name: String,
    #[props(default)] name_style: Option<String>,
    badges: Element,
    children: Element,
) -> Element {
    rsx! {
        div { class: "dxf-kit-profile",
            div { class: "dxf-kit-profile-banner", style: "{banner_style}" }
            div { class: "dxf-kit-profile-body",
                span { class: "dxf-kit-profile-avatar", {picture} }
                div { class: "dxf-kit-profile-name",
                    span { class: "dxf-kit-display", style: name_style, "{name}" }
                    {badges}
                }
                {children}
            }
        }
    }
}

/// Asked when a dialog with unsaved changes is closed.
#[component]
pub(crate) fn DiscardPrompt(on_keep: EventHandler<()>, on_discard: EventHandler<()>) -> Element {
    rsx! {
        ConfirmPrompt {
            title: crate::i18n::text("Discard changes?", &[]),
            help: crate::i18n::text("What you changed here hasn't been saved.", &[]),
            keep_label: crate::i18n::text("Keep editing", &[]),
            confirm_label: crate::i18n::text("Discard", &[]),
            on_keep,
            on_confirm: on_discard,
        }
    }
}

/// A question over the dialog or panel it is drawn in, which must be positioned.
#[component]
pub(crate) fn ConfirmPrompt(
    #[props(into)] title: String,
    #[props(into)] help: String,
    #[props(into)] keep_label: String,
    #[props(into)] confirm_label: String,
    on_keep: EventHandler<()>,
    on_confirm: EventHandler<()>,
) -> Element {
    use_hook(|| super::focus::focus_first(DISCARD));
    rsx! {
        div {
            class: "dxf-kit-discard-backdrop",
            onclick: move |e| { e.stop_propagation(); on_keep.call(()); },
            div {
                id: DISCARD,
                class: "dxf-kit-discard",
                role: "alertdialog",
                aria_modal: "true",
                aria_labelledby: "dxf-kit-discard-title",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DISCARD) {
                        on_keep.call(());
                    }
                },
                h3 { id: "dxf-kit-discard-title", class: "dxf-kit-display dxf-kit-discard-title", "{title}" }
                p { class: "dxf-kit-help", "{help}" }
                div { class: "dxf-kit-discard-actions",
                    button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", aria_label: "{keep_label}", onclick: move |_| on_keep.call(()),
                        "{keep_label}"
                    }
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", aria_label: "{confirm_label}", onclick: move |_| on_confirm.call(()),
                        "{confirm_label}"
                    }
                }
            }
        }
    }
}

/// Wraps a key's name on its way into a translated line, for `key_line` to find.
pub(crate) fn key(name: &str) -> String {
    format!("\u{1}{name}\u{1}")
}

/// A hint such as "Enter to send", the names passed through `key` in semibold.
pub(crate) fn key_line(line: &str) -> Element {
    rsx! {
        span {
            for (i, part) in line.split('\u{1}').enumerate() {
                if i % 2 == 1 { b { key: "{i}", "{part}" } } else { "{part}" }
            }
        }
    }
}

const DISCARD: &str = "dxf-kit-discard";

/// A boxed section: the head, an optional "Applies at once" chip and whatever
/// goes at its right edge, then the content.
#[component]
pub(crate) fn Card(
    icon_svg: &'static str,
    #[props(into)] title: String,
    #[props(default)] sub: Option<String>,
    #[props(default)] at_once: bool,
    #[props(default)] tail: Option<Element>,
    #[props(default)] danger: bool,
    children: Element,
) -> Element {
    rsx! {
        section { class: if danger { "dxf-kit-card dxf-kit-card-danger" } else { "dxf-kit-card" }, aria_label: "{title}",
            div { class: "dxf-kit-card-head",
                span { class: "dxf-kit-section-icon", {icon(icon_svg)} }
                div { class: "dxf-kit-section-text",
                    div { class: "dxf-kit-card-title-row",
                        h4 { class: "dxf-kit-display dxf-kit-section-title", "{title}" }
                        if at_once {
                            AtOnceChip {}
                        }
                    }
                    if let Some(sub) = sub {
                        p { class: "dxf-kit-section-sub", "{sub}" }
                    }
                }
                if let Some(tail) = tail {
                    {tail}
                }
            }
            {children}
        }
    }
}

/// Marks what is sent when it is made, not held for Save.
#[component]
pub(crate) fn AtOnceChip() -> Element {
    rsx! {
        span { class: "dxf-kit-chip", {icon(super::icons::CLOCK)} {crate::i18n::text("Applies at once", &[])} }
    }
}

/// `n` of `max` used: the count, and a bar that turns red when full.
#[component]
pub(crate) fn Meter(n: usize, max: usize) -> Element {
    let full = n >= max;
    let pct = (n * 100).checked_div(max).map_or(100, |p| p.min(100));
    rsx! {
        div { class: if full { "dxf-kit-meter dxf-kit-full" } else { "dxf-kit-meter" },
            span { class: "dxf-kit-meter-text", "{n}/{max}" }
            span {
                class: "dxf-kit-meter-track",
                role: "meter",
                aria_valuemin: "0",
                aria_valuemax: "{max}",
                aria_valuenow: "{n}",
                aria_label: crate::i18n::text("{0} of {1} used", &[n.to_string(), max.to_string()]),
                span { class: "dxf-kit-meter-fill", style: "width: {pct}%;" }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct ChoiceOption {
    pub icon: &'static str,
    pub title: String,
    pub help: String,
}

/// One-of-several as cards; a radio group, so the arrow keys move the choice.
#[component]
pub(crate) fn Choices(
    #[props(into)] label: String,
    options: Vec<ChoiceOption>,
    selected: usize,
    onpick: EventHandler<usize>,
    #[props(default = 2)] columns: usize,
) -> Element {
    let n = options.len();
    let group = use_hook(|| format!("dxf-kit-choices-{}", uuid::Uuid::new_v4()));
    let focus_at = {
        let group = group.clone();
        move |i: usize| {
            let group = serde_json::to_string(&group).unwrap_or_default();
            document::eval(&format!(
                "requestAnimationFrame(()=>{{const g=document.getElementById({group});const b=g&&g.querySelectorAll('[role=radio]')[{i}];if(b)b.focus();}});"
            ));
        }
    };
    rsx! {
        div {
            id: "{group}",
            class: "dxf-kit-choices",
            style: "grid-template-columns: repeat({columns}, minmax(0, 1fr));",
            role: "radiogroup",
            aria_label: "{label}",
            for (i, o) in options.into_iter().enumerate() {
                {
                    let focus_at = focus_at.clone();
                    rsx! {
                        button {
                            key: "{i}",
                            r#type: "button",
                            class: "dxf-kit-choice",
                            role: "radio",
                            aria_checked: "{i == selected}",
                            tabindex: if i == selected { "0" } else { "-1" },
                            onclick: move |_| onpick.call(i),
                            onkeydown: move |e: KeyboardEvent| {
                                let next = match e.key() {
                                    Key::ArrowRight | Key::ArrowDown => (i + 1) % n,
                                    Key::ArrowLeft | Key::ArrowUp => (i + n - 1) % n,
                                    _ => return,
                                };
                                e.prevent_default();
                                onpick.call(next);
                                focus_at(next);
                            },
                            span { class: "dxf-kit-choice-icon", {icon(o.icon)} }
                            span { class: "dxf-kit-choice-text",
                                strong { "{o.title}" }
                                span { class: "dxf-kit-help", "{o.help}" }
                            }
                            span { class: "dxf-kit-radio", aria_hidden: "true" }
                        }
                    }
                }
            }
        }
    }
}

/// A number with − and + beside it; typing past the bounds clamps.
#[component]
pub(crate) fn Stepper(
    value: u64,
    min: u64,
    max: u64,
    #[props(default = 1)] step: u64,
    #[props(into)] label: String,
    #[props(default)] suffix: Option<String>,
    #[props(default)] disabled: bool,
    onset: EventHandler<u64>,
) -> Element {
    rsx! {
        div { class: "dxf-kit-stepper",
            button {
                r#type: "button",
                class: "dxf-kit-step",
                aria_label: crate::i18n::text("Less", &[]),
                disabled: disabled || value <= min,
                onclick: move |_| onset.call(value.saturating_sub(step).max(min)),
                {icon(super::icons::MINUS)}
            }
            input {
                class: "dxf-kit-step-value dxf-kit-mono",
                r#type: "number",
                inputmode: "numeric",
                min: "{min}",
                max: "{max}",
                aria_label: "{label}",
                disabled,
                value: "{value}",
                oninput: move |e| {
                    let v = e.value().trim().parse::<u64>().unwrap_or(min);
                    onset.call(v.clamp(min, max));
                },
            }
            button {
                r#type: "button",
                class: "dxf-kit-step",
                aria_label: crate::i18n::text("More", &[]),
                disabled: disabled || value >= max,
                onclick: move |_| onset.call(value.saturating_add(step).min(max)),
                {icon(super::icons::PLUS)}
            }
            if let Some(s) = suffix {
                span { class: "dxf-kit-step-suffix", "{s}" }
            }
        }
    }
}
