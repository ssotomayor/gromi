//! The parts the Agents and Edit profile dialogs are built from: a header, sections,
//! switches, a profile card preview and a pinned Cancel / Save bar. Styled by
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
    on_close: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "dxf-sheet-heading dxf-kit-head",
            {picture}
            div { class: "dxf-kit-head-text",
                h2 { id: "{title_id}", class: "dxf-kit-display dxf-kit-title", "{title}" }
                span { class: "dxf-kit-sub", "{sub}" }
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
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "dxf-kit-switch-row",
            role: "switch",
            aria_checked: "{on}",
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
                {icon(super::icons::CHECK)}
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
                h3 { id: "dxf-kit-discard-title", class: "dxf-kit-display dxf-kit-discard-title", {crate::i18n::text("Discard changes?", &[])} }
                p { class: "dxf-kit-help", {crate::i18n::text("What you changed here hasn't been saved.", &[])} }
                div { class: "dxf-kit-discard-actions",
                    button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", aria_label: crate::i18n::text("Keep editing", &[]), onclick: move |_| on_keep.call(()),
                        {crate::i18n::text("Keep editing", &[])}
                    }
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", aria_label: crate::i18n::text("Discard", &[]), onclick: move |_| on_discard.call(()),
                        {crate::i18n::text("Discard", &[])}
                    }
                }
            }
        }
    }
}

const DISCARD: &str = "dxf-kit-discard";
