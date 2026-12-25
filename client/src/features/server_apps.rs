//! Server Settings' Apps tab: the operator's levers over every guild's apps
//! (#455, trap 39). Each is its own command, sent when it is made.

use dioxus::prelude::*;

use super::form_kit::{Card, ChoiceOption, Choices};
use crate::protocol::{AppsPolicy, ClientMessage};
use crate::state::{use_app_state, use_gateway};

const POLICIES: [AppsPolicy; 3] = [AppsPolicy::Open, AppsPolicy::Approved, AppsPolicy::Off];

#[component]
pub fn ServerAppsPanel() -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    {
        let gateway = gateway.clone();
        use_hook(move || gateway.send(ClientMessage::FetchServerApps));
    }
    let Some(apps) = state.read().server_apps.clone() else {
        return rsx! {
            p { class: "dxf-kit-help", {crate::i18n::text("Loading…", &[])} }
        };
    };
    let approve = {
        let gateway = gateway.clone();
        use_callback(move |(pubkey, approved): (String, bool)| {
            gateway.send(ClientMessage::SetAppApproved { pubkey, approved })
        })
    };
    let ban = {
        let gateway = gateway.clone();
        use_callback(move |(pubkey, banned): (String, bool)| {
            gateway.send(ClientMessage::SetAppBanned { pubkey, banned })
        })
    };
    let option = |icon, title: &str, help: &str| ChoiceOption {
        icon,
        title: crate::i18n::text(title, &[]),
        help: crate::i18n::text(help, &[]),
    };
    rsx! {
        Card {
            icon_svg: super::icons::PUZZLE,
            title: crate::i18n::text("Who can install apps", &[]),
            sub: crate::i18n::text("Your own installs and the agents you offer are never blocked. Changing this removes nothing already installed.", &[]),
            Choices {
                label: crate::i18n::text("Who can install apps", &[]),
                columns: 3,
                options: vec![
                    option(super::icons::USERS, "Any app", "Guild admins choose."),
                    option(super::icons::CHECK_CIRCLE, "Only approved", "Apps you list below."),
                    option(super::icons::LOCK, "No apps", "Nobody but you."),
                ],
                selected: POLICIES.iter().position(|p| *p == apps.policy).unwrap_or(0),
                onpick: move |i: usize| gateway.send(ClientMessage::SetAppsPolicy { policy: POLICIES[i] }),
            }
        }
        Card {
            icon_svg: super::icons::LIST,
            title: crate::i18n::text("Installed on this server", &[]),
            sub: crate::i18n::text("A ban removes the app from every guild on this server and stops it being installed again.", &[]),
            if apps.installs.is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("No guild has installed an app.", &[])} }
            } else {
                ul { class: "dxf-gs-list",
                    for item in apps.installs.iter().cloned() {
                        li { key: "{item.install.guild_id}-{item.install.bot_pubkey}", class: "dxf-gs-list-row",
                            span { class: "dxf-sv-app", aria_hidden: "true", {super::guilds::initials(&item.install.name)} }
                            div { class: "dxf-gs-grow",
                                div { class: "dxf-gs-strong dxf-gs-ellipsis",
                                    "{item.install.name}"
                                    if item.install.app.as_ref().is_some_and(|a| a.agent.is_some()) {
                                        span { class: "dxf-sv-ai", {crate::i18n::text("AI", &[])} }
                                    }
                                }
                                div { class: "dxf-gs-dim dxf-gs-ellipsis", {crate::i18n::text("In {0}", std::slice::from_ref(&item.guild_name))} }
                            }
                            button {
                                r#type: "button",
                                class: "dxf-btn-danger dxf-btn-sm",
                                aria_label: crate::i18n::text("Ban {0}", std::slice::from_ref(&item.install.name)),
                                onclick: { let k = item.install.bot_pubkey.clone(); move |_| ban.call((k.clone(), true)) },
                                {crate::i18n::text("Ban", &[])}
                            }
                        }
                    }
                }
            }
        }
        Card {
            icon_svg: super::icons::KEY,
            title: crate::i18n::text("Approve or ban by key", &[]),
            sub: crate::i18n::text("For apps nobody has installed yet.", &[]),
            div { class: "dxf-kit-pair",
                KeyList {
                    title: crate::i18n::text("Approved apps", &[]),
                    keys: apps.approved.clone(),
                    add: crate::i18n::text("Approve", &[]),
                    remove: crate::i18n::text("Remove", &[]),
                    onset: approve,
                }
                KeyList {
                    title: crate::i18n::text("Banned apps", &[]),
                    keys: apps.banned.clone(),
                    add: crate::i18n::text("Ban", &[]),
                    remove: crate::i18n::text("Lift ban", &[]),
                    danger: true,
                    onset: ban,
                }
            }
        }
    }
}

/// Keys on a list, each removable, and a field that adds one by npub or hex.
#[component]
fn KeyList(
    title: String,
    keys: Vec<String>,
    add: String,
    remove: String,
    #[props(default)] danger: bool,
    onset: Callback<(String, bool)>,
) -> Element {
    let mut typed = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let submit = use_callback(move |()| {
        let raw = typed.peek().trim().to_string();
        if raw.is_empty() {
            return;
        }
        match crate::identity::pubkey_from_input(&raw) {
            Ok(key) => {
                onset.call((key, true));
                typed.set(String::new());
                error.set(None);
            }
            Err(e) => error.set(Some(e)),
        }
    });
    rsx! {
        div { class: "dxf-kit-field",
            span { class: "dxf-kit-label", "{title}" }
            div { class: "dxf-sv-key",
                input {
                    class: "dxf-input dxf-kit-mono",
                    aria_label: "{title}",
                    placeholder: crate::i18n::text("App key (npub or hex)", &[]),
                    value: "{typed}",
                    oninput: move |e| typed.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| if e.key() == Key::Enter { submit.call(()) },
                }
                button {
                    r#type: "button",
                    class: if danger { "dxf-btn-danger" } else { "dxf-btn-quiet" },
                    disabled: typed().trim().is_empty(),
                    onclick: move |_| submit.call(()),
                    "{add}"
                }
            }
            if let Some(e) = error() {
                p { class: "dxf-kit-help dxf-kit-error", role: "alert", {crate::i18n::message(&e)} }
            }
            if keys.is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("None yet.", &[])} }
            }
            ul { class: "dxf-gs-list",
                for key in keys.iter().cloned() {
                    li { key: "{key}", class: "dxf-gs-list-row",
                        span { class: "dxf-gs-grow dxf-gs-ellipsis dxf-kit-mono dxf-gs-dim", title: "{key}", "{key}" }
                        button {
                            r#type: "button",
                            class: "dxf-btn-quiet dxf-btn-sm",
                            onclick: { let k = key.clone(); move |_| onset.call((k.clone(), false)) },
                            "{remove}"
                        }
                    }
                }
            }
        }
    }
}
