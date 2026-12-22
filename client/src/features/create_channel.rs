//! Create channel, opened from the guild menu. It waits for the server's answer:
//! the new channel closes it, a refusal stays inside it.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::form_kit::{ChoiceOption, Choices, Stepper, icon};
use crate::protocol::{ChannelKind, DividerStyle, Id};
use crate::state::{use_app_state, use_gateway};

const DIALOG: &str = "dxf-cc-dialog";
const NAME_INPUT: &str = "dxf-cc-name";
const KINDS: [ChannelKind; 3] = [ChannelKind::Text, ChannelKind::Voice, ChannelKind::Divider];
/// How long to wait for the new channel before saying nothing came back.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);
/// Channels of the list's end shown above the new one in the preview.
const PREVIEW_TAIL: usize = 3;

#[derive(Clone, PartialEq)]
struct Waiting {
    kind: ChannelKind,
    before: HashSet<Id>,
    toast: Option<String>,
}

#[component]
pub fn CreateChannelDialog(guild_id: Id, on_close: EventHandler<()>) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let menus = try_consume_context::<super::workspace_menus::WorkspaceMenus>();
    let mut kind = use_signal(|| ChannelKind::Text);
    let mut name = use_signal(String::new);
    let mut topic = use_signal(String::new);
    let mut style = use_signal(DividerStyle::default);
    let mut limit = use_signal(|| 0_u16);
    let mut error = use_signal(|| None::<String>);
    let mut waiting = use_signal(|| None::<Waiting>);

    use_hook(|| {
        super::focus::remember_opener();
        let id = serde_json::to_string(NAME_INPUT).unwrap_or_default();
        document::eval(&format!(
            "requestAnimationFrame(()=>{{const e=document.getElementById({id});if(e)e.focus();}});"
        ));
    });
    use_drop(super::focus::restore_opener);

    // The answer: our channel appearing, or a refusal arriving as the error toast.
    {
        let gateway = gateway.clone();
        use_effect(move || {
            let Some(w) = waiting() else { return };
            let s = state.read();
            let made = s
                .channels
                .iter()
                .filter(|c| c.guild_id == guild_id && c.kind == w.kind && !w.before.contains(&c.id))
                .max_by_key(|c| c.position)
                .map(|c| c.id);
            let refused = s
                .error_toast
                .clone()
                .filter(|t| Some(t) != w.toast.as_ref());
            drop(s);
            if let Some(id) = made {
                waiting.set(None);
                if w.kind == ChannelKind::Text {
                    super::channels::select_text_channel(&mut state, &gateway, id);
                } else if let Some(m) = menus {
                    let mut fresh = m.fresh_channel;
                    fresh.set(Some(id));
                }
                on_close.call(());
            } else if let Some(message) = refused {
                state.write().error_toast = None;
                waiting.set(None);
                error.set(Some(message));
            }
        });
    }

    let create = {
        let gateway = gateway.clone();
        use_callback(move |()| {
            if waiting.peek().is_some() {
                return;
            }
            let k = kind();
            let Some(message) =
                crate::channel_admin::create(guild_id, &name(), k, style(), limit(), &topic())
            else {
                return;
            };
            let (before, toast) = {
                let s = state.peek();
                (
                    s.channels
                        .iter()
                        .filter(|c| c.guild_id == guild_id)
                        .map(|c| c.id)
                        .collect(),
                    s.error_toast.clone(),
                )
            };
            error.set(None);
            waiting.set(Some(Waiting {
                kind: k,
                before,
                toast,
            }));
            gateway.send(message);
            spawn(async move {
                gromi_rt::time::sleep(PATIENCE).await;
                if waiting.peek().is_some() {
                    waiting.set(None);
                    error.set(Some(crate::i18n::text(
                        "No answer from the server. Try again.",
                        &[],
                    )));
                }
            });
        })
    };

    let guild_name = state
        .read()
        .guilds
        .iter()
        .find(|g| g.id == guild_id)
        .map(|g| g.name.clone())
        .unwrap_or_default();
    let tail: Vec<crate::protocol::Channel> = {
        let s = state.read();
        let mut here: Vec<_> = s
            .channels
            .iter()
            .filter(|c| c.guild_id == guild_id)
            .cloned()
            .collect();
        here.sort_by_key(|c| c.position);
        let skip = here.len().saturating_sub(PREVIEW_TAIL);
        here.into_iter().skip(skip).collect()
    };
    let k = kind();
    let busy = waiting().is_some();
    let empty = name().trim().is_empty();
    let shown_name = if empty {
        match k {
            ChannelKind::Divider => crate::i18n::text("Divider text", &[]),
            _ => crate::i18n::text("new-channel", &[]),
        }
    } else {
        name().trim().to_string()
    };
    let create_label = match k {
        ChannelKind::Text => crate::i18n::text("Create text channel", &[]),
        ChannelKind::Voice => crate::i18n::text("Create voice channel", &[]),
        ChannelKind::Divider | ChannelKind::Category => crate::i18n::text("Create divider", &[]),
    };
    let kind_options = vec![
        ChoiceOption {
            icon: super::icons::HASH,
            title: crate::i18n::text("Text", &[]),
            help: crate::i18n::text("Messages, pictures and files", &[]),
        },
        ChoiceOption {
            icon: super::icons::SPEAKER,
            title: crate::i18n::text("Voice", &[]),
            help: crate::i18n::text("Talk, share your screen, play sounds", &[]),
        },
        ChoiceOption {
            icon: super::icons::MINUS,
            title: crate::i18n::text("Divider", &[]),
            help: crate::i18n::text("A heading that groups the channels under it", &[]),
        },
    ];
    let on_enter = move |e: KeyboardEvent| {
        if e.key() == Key::Enter {
            e.prevent_default();
            create.call(());
        }
    };

    rsx! {
        div {
            class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
            onclick: move |_| on_close.call(()),
            super::form_kit::KitStyle {}
            style { {include_str!("../../assets/create_channel.css")} }
            div {
                id: DIALOG,
                class: "dxf-sheet dxf-modal-in dxf-kit-dialog dxf-cc-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "dxf-cc-title",
                "data-dxf-steady": "true",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DIALOG) {
                        on_close.call(());
                    }
                },
                super::form_kit::DialogHead {
                    title_id: "dxf-cc-title",
                    title: crate::i18n::text("Create a channel", &[]),
                    sub: crate::i18n::text("in {0}", &[guild_name]),
                    picture: rsx! { span { class: "dxf-kit-section-icon dxf-cc-head-icon", {icon(super::icons::PLUS)} } },
                    on_close: move |_| on_close.call(()),
                }
                div { class: "dxf-cc-body",
                    div { class: "dxf-cc-form",
                        div { class: "dxf-kit-field",
                            span { class: "dxf-kit-label", {crate::i18n::text("Kind", &[])} }
                            Choices {
                                label: crate::i18n::text("Kind", &[]),
                                options: kind_options,
                                selected: KINDS.iter().position(|x| *x == k).unwrap_or(0),
                                columns: 3,
                                onpick: move |i: usize| kind.set(KINDS[i]),
                            }
                        }
                        div { class: "dxf-kit-field",
                            label { class: "dxf-kit-label", r#for: NAME_INPUT,
                                if k == ChannelKind::Divider { {crate::i18n::text("Divider text", &[])} } else { {crate::i18n::text("Channel name", &[])} }
                            }
                            div { class: "dxf-cc-name",
                                match k {
                                    ChannelKind::Text => rsx! { span { class: "dxf-cc-prefix", {icon(super::icons::HASH)} } },
                                    ChannelKind::Voice => rsx! { span { class: "dxf-cc-prefix", {icon(super::icons::SPEAKER)} } },
                                    ChannelKind::Divider | ChannelKind::Category => rsx! {},
                                }
                                input {
                                    id: NAME_INPUT,
                                    class: "dxf-input dxf-cc-name-input",
                                    maxlength: 64,
                                    value: "{name}",
                                    aria_invalid: "{error().is_some()}",
                                    oninput: move |e| name.set(e.value()),
                                    onkeydown: on_enter,
                                }
                                if k == ChannelKind::Divider {
                                    div { class: "dxf-cc-emoji",
                                        super::channels::TopicEmojiPicker {
                                            guild_id,
                                            title: crate::i18n::text("Add an emoji", &[]),
                                            on_pick: move |emoji: String| name.with_mut(|n| n.push_str(&emoji)),
                                        }
                                    }
                                }
                            }
                            p { class: "dxf-kit-help",
                                if k == ChannelKind::Divider {
                                    {crate::i18n::text("Text, an emoji, or both.", &[])}
                                } else {
                                    {crate::i18n::text("Lowercase is fine; spaces and emoji work too.", &[])}
                                }
                            }
                        }
                        match k {
                            ChannelKind::Text => rsx! {
                                div { class: "dxf-kit-field",
                                    label { class: "dxf-kit-label", r#for: "dxf-cc-topic", {crate::i18n::text("Topic (optional)", &[])} }
                                    input {
                                        id: "dxf-cc-topic",
                                        class: "dxf-input",
                                        maxlength: 1024,
                                        value: "{topic}",
                                        oninput: move |e| topic.set(e.value()),
                                        onkeydown: on_enter,
                                    }
                                    p { class: "dxf-kit-help", {crate::i18n::text("Shown under the channel name at the top of the chat.", &[])} }
                                }
                            },
                            ChannelKind::Voice => rsx! {
                                div { class: "dxf-kit-field",
                                    span { class: "dxf-kit-label", {crate::i18n::text("How many people can be in it", &[])} }
                                    Choices {
                                        label: crate::i18n::text("How many people can be in it", &[]),
                                        options: vec![
                                            ChoiceOption {
                                                icon: super::icons::USERS,
                                                title: crate::i18n::text("No limit", &[]),
                                                help: crate::i18n::text("Anyone who can see it joins.", &[]),
                                            },
                                            ChoiceOption {
                                                icon: super::icons::LOCK,
                                                title: crate::i18n::text("Up to", &[]),
                                                help: crate::i18n::text("A full channel turns new people away.", &[]),
                                            },
                                        ],
                                        selected: usize::from(limit() > 0),
                                        onpick: move |i: usize| limit.set(if i == 0 { 0 } else { limit().max(4) }),
                                    }
                                    if limit() > 0 {
                                        div { class: "dxf-cc-line",
                                            Stepper {
                                                value: u64::from(limit()),
                                                min: 1,
                                                max: MAX_LIMIT,
                                                label: crate::i18n::text("People at most", &[]),
                                                suffix: crate::i18n::text("people", &[]),
                                                onset: move |v: u64| limit.set(u16::try_from(v).unwrap_or(1)),
                                            }
                                        }
                                    }
                                    p { class: "dxf-kit-help", {crate::i18n::text("Everyone can still see who is inside.", &[])} }
                                }
                            },
                            ChannelKind::Divider | ChannelKind::Category => rsx! {
                                div { class: "dxf-kit-field",
                                    span { class: "dxf-kit-label", {crate::i18n::text("Style", &[])} }
                                    div { class: "dxf-cc-styles", role: "radiogroup", aria_label: crate::i18n::text("Style", &[]),
                                        for (s, label) in [(DividerStyle::Title, "Title, line after"), (DividerStyle::Centered, "Centred between lines")] {
                                            button {
                                                key: "{label}",
                                                r#type: "button",
                                                class: "dxf-kit-choice dxf-cc-style",
                                                role: "radio",
                                                aria_checked: "{style() == s}",
                                                onclick: move |_| style.set(s),
                                                DividerSample { style: s, text: shown_name.clone() }
                                                span { class: "dxf-kit-help", {crate::i18n::label(label)} }
                                            }
                                        }
                                    }
                                }
                            },
                        }
                    }
                    aside { class: "dxf-cc-aside", aria_label: crate::i18n::text("Preview", &[]),
                        span { class: "dxf-kit-overline", {crate::i18n::text("In the channel list", &[])} }
                        div { class: "dxf-cc-list",
                            for c in tail.iter() {
                                PreviewRow { key: "{c.id}", kind: c.kind, name: c.name.clone(), style: c.divider, fresh: false }
                            }
                            PreviewRow { kind: k, name: shown_name.clone(), style: style(), fresh: true }
                        }
                        p { class: "dxf-kit-help", {crate::i18n::text("New channels go at the end. Drag them, or use Move up and Move down in their menu.", &[])} }
                    }
                }
                div { class: "dxf-kit-bar",
                    span { class: "dxf-kit-bar-hint", role: "status",
                        if let Some(e) = error() {
                            span { class: "dxf-kit-error", {crate::i18n::message(&e)} }
                        } else if busy {
                            {crate::i18n::text("Creating…", &[])}
                        } else {
                            {crate::i18n::text("Set who can see it from the channel's menu afterwards.", &[])}
                        }
                    }
                    button {
                        r#type: "button",
                        class: "dxf-btn-quiet dxf-btn-lg",
                        onclick: move |_| on_close.call(()),
                        {crate::i18n::text("Cancel", &[])}
                    }
                    button {
                        r#type: "button",
                        class: "dxf-cta dxf-btn-lg",
                        disabled: empty || busy,
                        onclick: move |_| create.call(()),
                        {icon(super::icons::PLUS)}
                        "{create_label}"
                    }
                }
            }
        }
    }
}

/// The largest limit the stepper offers.
const MAX_LIMIT: u64 = 99;

#[component]
fn DividerSample(style: DividerStyle, text: String) -> Element {
    rsx! {
        span { class: "dxf-cc-divider", aria_hidden: "true",
            if style == DividerStyle::Centered {
                span { class: "dxf-cc-rule" }
            }
            span { class: "dxf-cc-divider-text", "{text}" }
            span { class: "dxf-cc-rule" }
        }
    }
}

#[component]
fn PreviewRow(kind: ChannelKind, name: String, style: DividerStyle, fresh: bool) -> Element {
    let class = if fresh {
        "dxf-cc-row dxf-cc-fresh"
    } else {
        "dxf-cc-row"
    };
    rsx! {
        div { class: "{class}",
            match kind {
                ChannelKind::Divider => rsx! { DividerSample { style, text: name } },
                ChannelKind::Voice => rsx! { {icon(super::icons::SPEAKER)} span { class: "dxf-cc-ellipsis", "{name}" } },
                _ => rsx! { {icon(super::icons::HASH)} span { class: "dxf-cc-ellipsis", "{name}" } },
            }
        }
    }
}
