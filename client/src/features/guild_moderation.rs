//! Guild settings' Moderation tab: retention (held for Save), and kicks, bans and
//! the audit log, which act at once.

use dioxus::prelude::*;

use super::form_kit::{Card, Stepper, Switch, icon};
use crate::guild_settings_form as form;
use crate::identity::truncate_pubkey;
use crate::protocol::{ClientMessage, Id};
use crate::state::{use_app_state, use_gateway};

/// Where the days start when "as long as the server allows" is turned off.
const FIRST_DAYS: u64 = 7;

#[component]
pub fn ModerationTab(
    guild_id: Id,
    retention: Signal<String>,
    can_kick: bool,
    can_ban: bool,
) -> Element {
    let state = use_app_state();
    let cap = state.read().server_info.limits.max_message_retention_days;
    // With a cap, "blank" is stored as the cap (`Draft::of`), so both read as the switch on.
    let longest = cap.map(|c| c.to_string()).unwrap_or_default();
    let typed = retention().trim().to_string();
    let as_long = typed.is_empty() || typed == longest;
    let days = typed.parse::<u64>().unwrap_or(FIRST_DAYS);
    let max = u64::from(cap.unwrap_or(3650));

    rsx! {
        Card {
            icon_svg: super::icons::CLOCK,
            title: crate::i18n::text("Message retention", &[]),
            sub: match cap {
                Some(cap) => crate::i18n::text("Messages older than this are deleted (hourly sweep). This server keeps them at most {0} days, which also applies when blank.", &[cap.to_string()]),
                None => crate::i18n::text("Messages older than this are deleted (hourly sweep). Blank keeps everything forever.", &[]),
            },
            Switch {
                label: crate::i18n::text("Keep as long as the server allows", &[]),
                help: match cap {
                    Some(cap) => crate::i18n::text("At most {0} days on this server.", &[cap.to_string()]),
                    None => crate::i18n::text("Forever, on this server.", &[]),
                },
                on: as_long,
                onchange: move |on: bool| {
                    let next = if on { longest.clone() } else { FIRST_DAYS.min(max).to_string() };
                    retention.set(next);
                },
            }
            if !as_long {
                div { class: "dxf-gs-row",
                    span { class: "dxf-kit-label dxf-gs-grow", {crate::i18n::text("Delete messages older than", &[])} }
                    Stepper {
                        value: days.min(max),
                        min: 1,
                        max,
                        label: crate::i18n::text("Days to keep messages", &[]),
                        suffix: crate::i18n::text("days", &[]),
                        onset: move |v: u64| retention.set(v.to_string()),
                    }
                }
            }
        }
        if can_kick || can_ban {
            ByKeyModeration { guild_id, can_kick, can_ban }
        }
        if can_ban {
            Bans { guild_id }
        }
        AuditLog { guild_id }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ByKey {
    Kick,
    Ban,
}

/// Kick or ban by npub, for someone the member list doesn't show: a ban also
/// holds for a key that never joined.
#[component]
fn ByKeyModeration(guild_id: Id, can_kick: bool, can_ban: bool) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut input = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut confirm = use_signal(|| None::<(ByKey, String)>);

    let mut ask = move |action: ByKey| match crate::identity::pubkey_from_input(&input()) {
        Ok(key) => {
            error.set(None);
            confirm.set(Some((action, key)));
        }
        Err(why) => error.set(Some(why)),
    };

    rsx! {
        Card {
            icon_svg: super::icons::KEY,
            title: crate::i18n::text("Kick or ban by key", &[]),
            sub: crate::i18n::text("For people who aren't in the member list. Both ask to confirm.", &[]),
            at_once: true,
            match confirm() {
                None => rsx! {
                    div { class: "dxf-gs-row",
                        input {
                            class: "dxf-input dxf-kit-mono dxf-gs-grow",
                            aria_label: crate::i18n::text("Key to kick or ban", &[]),
                            placeholder: crate::i18n::text("npub1… or hex key", &[]),
                            value: "{input}",
                            oninput: move |e| { error.set(None); input.set(e.value()); },
                        }
                        if can_kick {
                            button { r#type: "button", class: "dxf-btn-quiet", onclick: move |_| ask(ByKey::Kick), {crate::i18n::text("Kick", &[])} }
                        }
                        if can_ban {
                            button { r#type: "button", class: "dxf-btn-danger", onclick: move |_| ask(ByKey::Ban), {crate::i18n::text("Ban", &[])} }
                        }
                    }
                    if let Some(e) = error() {
                        p { class: "dxf-kit-error", role: "alert", {crate::i18n::message(&e)} }
                    }
                },
                Some((action, key)) => {
                    let name = state.read().display_name(&key);
                    let question = match action {
                        ByKey::Kick => crate::i18n::text("Kick {0}? They lose their roles, level and rank here. They can rejoin later, starting over.", &[name]),
                        ByKey::Ban => crate::i18n::text("Ban {0}? They lose their roles, level and rank here, and can't rejoin, even by invite.", &[name]),
                    };
                    let verb = match action {
                        ByKey::Kick => crate::i18n::text("Kick", &[]),
                        ByKey::Ban => crate::i18n::text("Ban", &[]),
                    };
                    let gw = gateway.clone();
                    rsx! {
                        div { class: "dxf-gs-confirm", role: "alertdialog", aria_label: "{question}",
                            p { class: "dxf-gs-confirm-text", "{question}" }
                            div { class: "dxf-gs-row",
                                button {
                                    r#type: "button",
                                    class: "dxf-btn-quiet",
                                    onclick: move |_| confirm.set(None),
                                    {crate::i18n::text("Cancel", &[])}
                                }
                                button {
                                    r#type: "button",
                                    class: "dxf-btn-danger",
                                    onclick: move |_| {
                                        let user_pubkey = key.clone();
                                        gw.send(match action {
                                            ByKey::Kick => ClientMessage::KickMember { guild_id, user_pubkey },
                                            ByKey::Ban => ClientMessage::BanMember { guild_id, user_pubkey },
                                        });
                                        input.set(String::new());
                                        confirm.set(None);
                                    },
                                    "{verb}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Bans(guild_id: Id) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let bans = use_memo(move || {
        state
            .read()
            .bans
            .get(&guild_id)
            .cloned()
            .unwrap_or_default()
    });
    let more_bans = state.read().ban_next.contains_key(&guild_id);
    let ban_gateway = gateway.clone();
    let load_bans = use_callback(move |()| {
        if let Some(after) = state.write().ban_next.remove(&guild_id) {
            ban_gateway.send(ClientMessage::FetchBans {
                guild_id,
                after: Some(after),
                limit: None,
            });
        }
    });

    rsx! {
        Card { icon_svg: super::icons::USER_X, title: crate::i18n::text("Bans", &[]), at_once: true,
            if bans().is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("Nobody is banned.", &[])} }
            }
            ul { class: "dxf-gs-list",
                onscroll: move |e| {
                    if e.scroll_top() + f64::from(e.client_height() + 80) >= f64::from(e.scroll_height()) {
                        load_bans.call(());
                    }
                },
                for banned in bans().iter().cloned() {
                    {
                        let gw = gateway.clone();
                        let pk = banned.pubkey.clone();
                        rsx! {
                            li { key: "{banned.pubkey}", class: "dxf-gs-list-row",
                                span { class: "dxf-gs-grow dxf-gs-ellipsis", title: "{banned.pubkey}",
                                    span { class: "dxf-gs-strong", "{banned.username} " }
                                    span { class: "dxf-kit-mono dxf-gs-dim", "{truncate_pubkey(&banned.pubkey)}" }
                                }
                                button {
                                    r#type: "button",
                                    class: "dxf-btn-quiet dxf-btn-sm",
                                    onclick: move |_| gw.send(ClientMessage::UnbanMember {
                                        guild_id,
                                        user_pubkey: pk.clone(),
                                    }),
                                    {crate::i18n::text("Unban", &[])}
                                }
                            }
                        }
                    }
                }
            }
            if more_bans {
                button { r#type: "button", class: "dxf-btn-quiet dxf-btn-sm dxf-gs-self-start", onclick: move |_| load_bans.call(()), {crate::i18n::text("Load more", &[])} }
            }
        }
    }
}

#[component]
fn AuditLog(guild_id: Id) -> Element {
    let state = use_app_state();
    let all = use_memo(move || {
        state
            .read()
            .audit_logs
            .get(&guild_id)
            .map(|log| log.iter().rev().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    });
    let mut filter = use_signal(String::new);
    let mut shown = use_signal(|| form::AUDIT_SHOWN);
    let kinds = form::audit_kinds(&all());
    let picked: Vec<_> = all()
        .into_iter()
        .filter(|e| filter().is_empty() || e.action == filter())
        .collect();
    let more = picked.len() > shown();
    let now = chrono::Utc::now().timestamp_millis();
    let rows: Vec<form::AuditRow> = picked
        .iter()
        .take(shown())
        .map(|e| form::audit_row(&state.read(), guild_id, e))
        .collect();

    rsx! {
        Card {
            icon_svg: super::icons::BOOKMARK,
            title: crate::i18n::text("Audit log", &[]),
            sub: crate::i18n::text("What moderators and admins did here.", &[]),
            tail: rsx! {
                select {
                    class: "dxf-input dxf-gs-filter",
                    aria_label: crate::i18n::text("Show actions", &[]),
                    value: "{filter}",
                    onchange: move |e| { filter.set(e.value()); shown.set(form::AUDIT_SHOWN); },
                    option { value: "", {crate::i18n::text("All actions", &[])} }
                    for k in kinds.iter() {
                        option {
                            key: "{k}",
                            value: "{k}",
                            selected: filter() == *k,
                            {form::audit_label(k, "").map(crate::i18n::label).unwrap_or(k)}
                        }
                    }
                }
            },
            if rows.is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("No moderation actions yet.", &[])} }
            } else {
                div { class: "dxf-gs-table-wrap",
                    table { class: "dxf-gs-table",
                        thead {
                            tr {
                                th { scope: "col", {crate::i18n::text("Who", &[])} }
                                th { scope: "col", span { class: "dxf-kit-sr", {crate::i18n::text("Kind", &[])} } }
                                th { scope: "col", {crate::i18n::text("Action", &[])} }
                                th { scope: "col", {crate::i18n::text("On", &[])} }
                                th { scope: "col", {crate::i18n::text("Details", &[])} }
                                th { scope: "col", {crate::i18n::text("When", &[])} }
                            }
                        }
                        tbody {
                            for (i, r) in rows.iter().cloned().enumerate() {
                                tr { key: "{r.at_ms}-{i}",
                                    td { class: "dxf-gs-ellipsis dxf-gs-strong", title: "{r.actor_key}", "{r.actor}" }
                                    td { class: "dxf-gs-audit-icon", {icon(audit_icon(&r.action))} }
                                    td {
                                        if r.label.is_empty() {
                                            span { class: "dxf-kit-mono", "{r.action}" }
                                        } else {
                                            {crate::i18n::label(r.label)}
                                        }
                                    }
                                    td { class: "dxf-gs-ellipsis", "{r.target}" }
                                    td { class: "dxf-gs-ellipsis dxf-gs-dim", title: "{r.detail}", "{r.detail}" }
                                    td { class: "dxf-gs-dim dxf-gs-nowrap",
                                        time { title: form::full_date(r.at_ms), {form::ago(r.at_ms, now)} }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if more {
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet dxf-btn-sm dxf-gs-self-start",
                    onclick: move |_| shown.set(shown() + form::AUDIT_SHOWN),
                    {crate::i18n::text("Load more", &[])}
                }
            }
        }
    }
}

fn audit_icon(action: &str) -> &'static str {
    use super::icons;
    match action {
        "kick" | "ban" | "unban" => icons::USER_X,
        "set_panic_mode" | "auto_panic" => icons::ALERT,
        "set_join_gate" => icons::SHIELD,
        "channel_access" => icons::EYE,
        "move_voice" | "disconnect_voice" => icons::SPEAKER,
        _ => icons::INFO,
    }
}
