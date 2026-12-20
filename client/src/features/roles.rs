use dioxus::prelude::*;

use super::form_kit::{Card, icon};
use crate::protocol::{Id, Leveling, MemberSort, Permission, Role};
use crate::role_admin;
use crate::state::{use_app_state, use_gateway};

/// The Roles tab. Everything here applies at once, as the server applies it; the
/// member-list order also moves `leveling`, the draft, so Save can't send it back.
#[component]
pub fn RolesTab(guild_id: Id, leveling: Signal<Leveling>, can_manage: bool) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let sort = state
        .read()
        .guilds
        .iter()
        .find(|g| g.id == guild_id)
        .map(|g| g.leveling.member_sort)
        .unwrap_or_default();
    let sorts = [
        (MemberSort::Name, "By name"),
        (MemberSort::Level, "By level — most experienced first"),
        (MemberSort::Role, "By role — in the order below"),
        (MemberSort::Rank, "By rank — highest first"),
    ];
    let value = |s: MemberSort| match s {
        MemberSort::Name => "name",
        MemberSort::Level => "level",
        MemberSort::Role => "role",
        MemberSort::Rank => "rank",
    };
    let shown = sorts
        .iter()
        .find(|(s, _)| *s == sort)
        .map(|(_, l)| *l)
        .unwrap_or("By name");

    let order = rsx! {
                Card { icon_svg: super::icons::USERS, title: crate::i18n::text("Member list order", &[]),
                    if can_manage {
                        select {
                            class: "dxf-input",
                            aria_label: crate::i18n::text("Member list order", &[]),
                            value: value(sort),
                            onchange: move |e| {
                                let next = match e.value().as_str() {
                                    "level" => MemberSort::Level,
                                    "role" => MemberSort::Role,
                                    "rank" => MemberSort::Rank,
                                    _ => MemberSort::Name,
                                };
                                let g = state.read().guilds.iter().find(|g| g.id == guild_id).cloned();
                                if let Some(g) = g {
                                    gateway.send(crate::guild_settings_form::sort_members(&g, &mut leveling.write(), next));
                                }
                            },
                            for (s, label) in sorts {
                                option { key: "{value(s)}", value: value(s), selected: s == sort, {crate::i18n::label(label)} }
                            }
                        }
                    } else {
                        p { class: "dxf-kit-label", {crate::i18n::label(shown)} }
                    }
                    p { class: "dxf-kit-help",
                        {crate::i18n::text("Applies at once. Whoever is online or in voice still comes first; by role or by rank, each online member is listed under their highest role or their rank.", &[])}
                    }
                }
    };

    rsx! {
        RolesEditor { guild_id, order }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Editing {
    None,
    New,
    Role(Id),
}

/// A role saves on its own button, not with the guild settings' Save: a role
/// change reaches members at once, as the server applies it.
#[component]
fn RolesEditor(guild_id: Id, order: Element) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();

    let roles: Vec<Role> = use_memo(move || state.read().roles_of(guild_id).to_vec())();
    let holders = use_memo(move || {
        let s = state.read();
        let members = s.members_of(guild_id);
        s.roles_of(guild_id)
            .iter()
            .map(|r| {
                (
                    r.id,
                    members.iter().filter(|m| m.roles.contains(&r.id)).count(),
                )
            })
            .collect::<std::collections::HashMap<Id, usize>>()
    });
    let is_owner = state.read().is_owner(guild_id);

    let mut editing = use_signal(|| Editing::None);
    let mut name = use_signal(String::new);
    let mut color = use_signal(|| None::<String>);
    let mut perms = use_signal(Vec::<Permission>::new);
    let mut dragging = use_signal(|| None::<Id>);
    let mut drop_target = use_signal(|| None::<Id>);
    let ids: Vec<Id> = roles.iter().map(|r| r.id).collect();

    // The first role is open from the start, so the editor is never an empty box.
    let first = roles.first().cloned();
    use_hook(move || {
        if let Some(r) = first {
            editing.set(Editing::Role(r.id));
            name.set(r.name);
            color.set(r.color);
            perms.set(r.permissions);
        }
    });
    // A role deleted here or elsewhere closes its editor.
    if let Editing::Role(id) = editing()
        && !ids.contains(&id)
    {
        editing.set(Editing::None);
    }

    let mut open = move |r: Option<Role>| match r {
        Some(r) => {
            editing.set(Editing::Role(r.id));
            name.set(r.name);
            color.set(r.color);
            perms.set(r.permissions);
        }
        None => {
            editing.set(Editing::New);
            name.set(String::new());
            color.set(None);
            perms.set(Vec::new());
        }
    };

    let submit = {
        let gateway = gateway.clone();
        move |_| {
            let id = match editing() {
                Editing::Role(id) => Some(id),
                Editing::New => None,
                Editing::None => return,
            };
            if role_admin::save(&gateway, guild_id, id, &name(), color(), perms()) && id.is_none() {
                editing.set(Editing::None);
            }
        }
    };
    let editing_id = match editing() {
        Editing::Role(id) => Some(id),
        _ => None,
    };
    let held_by = editing_id
        .and_then(|id| holders().get(&id).copied())
        .unwrap_or(0);

    rsx! {
        div { class: "dxf-gs-roles",
        div { class: "dxf-gs-roles-left",
        {order}
        Card {
            icon_svg: super::icons::SHIELD,
            title: crate::i18n::text("Roles", &[]),
            sub: if roles.len() > 1 { Some(crate::i18n::text("Drag to reorder. The top role is listed first when members are ordered by role.", &[])) } else { None },
            tail: rsx! {
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet dxf-btn-sm",
                    aria_pressed: "{editing() == Editing::New}",
                    onclick: move |_| open(None),
                    {icon(super::icons::PLUS)}
                    {crate::i18n::text("New role", &[])}
                }
            },
            if roles.is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("No roles yet. Create one below, then assign it from the member list (right-click a member).", &[])} }
            }
            ul {
                class: "dxf-gs-role-list",
                aria_label: crate::i18n::text("Defined roles", &[]),
                // Pointer drag, not HTML5 DnD: Windows turns HTML5 DnD off
                // while the wry file-drop handler is installed.
                onpointerup: {
                    let gateway = gateway.clone();
                    let ids = ids.clone();
                    move |_| {
                        if let (Some(moved), Some(target)) = (dragging(), drop_target()) {
                            role_admin::reorder(&gateway, guild_id, &ids, moved, target);
                        }
                        dragging.set(None);
                        drop_target.set(None);
                    }
                },
                onpointerleave: move |_| {
                    dragging.set(None);
                    drop_target.set(None);
                },
                onpointercancel: move |_| {
                    dragging.set(None);
                    drop_target.set(None);
                },
                for role in roles.iter().cloned() {
                    {
                        let rid = role.id;
                        let lifted = dragging() == Some(rid);
                        let target = dragging().is_some() && drop_target() == Some(rid) && !lifted;
                        let granted = role.permissions.iter().filter(|p| p.on_roles()).count();
                        let members = holders().get(&rid).copied().unwrap_or(0);
                        let count = format!(
                            "{} · {}",
                            crate::i18n::plural("{0} permission", "{0} permissions", granted),
                            crate::i18n::plural("{0} member", "{0} members", members),
                        );
                        let dot = role.color.clone().map(|c| format!("background-color: {c};")).unwrap_or_default();
                        let chosen = role.clone();
                        rsx! {
                            li {
                                key: "{rid}",
                                class: "dxf-gs-role-row",
                                "data-lifted": "{lifted}",
                                "data-target": "{target}",
                                onpointerenter: move |_| {
                                    if dragging().is_some() {
                                        drop_target.set(Some(rid));
                                    }
                                },
                                span {
                                    class: "dxf-gs-grip",
                                    aria_hidden: "true",
                                    title: crate::i18n::text("Drag to reorder", &[]),
                                    onpointerdown: move |e: PointerEvent| {
                                        if e.held_buttons().contains(dioxus::html::input_data::MouseButton::Primary) {
                                            dragging.set(Some(rid));
                                            drop_target.set(None);
                                        }
                                    },
                                    "⋮⋮"
                                }
                                button {
                                    r#type: "button",
                                    class: "dxf-gs-role-pick",
                                    aria_pressed: "{editing_id == Some(rid)}",
                                    onclick: move |_| open(Some(chosen.clone())),
                                    span { class: "dxf-gs-role-dot", style: "{dot}" }
                                    span { class: "dxf-gs-role-text",
                                        span { class: "dxf-gs-strong dxf-gs-ellipsis", "{role.name}" }
                                        span { class: "dxf-gs-dim", "{count}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !roles.is_empty() {
                p { class: "dxf-kit-note", {icon(super::icons::INFO)} {crate::i18n::text("Give roles from the member list (right-click a member).", &[])} }
            }
        }
        }
        div { class: "dxf-gs-roles-right",
        if editing() == Editing::None {
            div { class: "dxf-gs-role-empty",
                {icon(super::icons::SHIELD)}
                p { class: "dxf-kit-help", {crate::i18n::text("Pick a role to edit it, or make a new one.", &[])} }
            }
        } else {
            section { class: "dxf-kit-card dxf-gs-role-editor", aria_label: crate::i18n::text("Edit role", &[]),
                div { class: "dxf-kit-card-head",
                    span { class: "dxf-gs-role-dot dxf-gs-role-dot-big", style: color().map(|c| format!("background-color: {c};")).unwrap_or_default() }
                    div { class: "dxf-kit-section-text",
                        h4 { class: "dxf-kit-display dxf-kit-section-title",
                            if editing() == Editing::New { {crate::i18n::text("New role", &[])} } else { {crate::i18n::text("Edit role", &[])} }
                        }
                    }
                }
                div { class: "dxf-gs-row",
                    div { class: "dxf-kit-field dxf-gs-grow",
                        label { class: "dxf-kit-label", r#for: "dxf-gs-role-name", {crate::i18n::text("Name", &[])} }
                        input {
                            id: "dxf-gs-role-name",
                            class: "dxf-input",
                            placeholder: crate::i18n::text("Role name (e.g. Moderator)", &[]),
                            value: "{name}",
                            maxlength: 32,
                            oninput: move |e| name.set(e.value()),
                        }
                    }
                    div { class: "dxf-kit-field",
                        span { class: "dxf-kit-label", {crate::i18n::text("Colour", &[])} }
                        label { class: "dxf-gs-colour", style: color().map(|c| format!("background-color: {c};")).unwrap_or_default(),
                            {icon(super::icons::PALETTE)}
                            input {
                                r#type: "color",
                                class: "dxf-kit-file",
                                aria_label: crate::i18n::text("Role colour", &[]),
                                // The picker needs a starting value; the role has none until one is picked.
                                value: "{color().unwrap_or_else(|| \"#e0a06a\".into())}",
                                oninput: move |e| color.set(Some(e.value())),
                            }
                        }
                    }
                }
                p { class: "dxf-kit-help", {crate::i18n::text("Everyone can already read, post, react, upload, send stickers and join voice. A role adds the powers below.", &[])} }
                for (group, grants) in role_admin::grant_groups(is_owner) {
                    div { key: "{group}", class: "dxf-gs-perm-group", role: "group", aria_label: crate::i18n::label(group),
                        div { class: "dxf-kit-overline", {crate::i18n::label(group)} }
                        for grant in grants {
                            {
                                let (p, owner_only, locked) = (grant.permission, grant.owner_only, grant.locked);
                                let on = perms.read().contains(&p);
                                rsx! {
                                    button {
                                        key: "{p.label()}",
                                        r#type: "button",
                                        class: "dxf-kit-switch-row dxf-gs-perm",
                                        role: "switch",
                                        aria_checked: "{on}",
                                        disabled: locked,
                                        onclick: move |_| {
                                            let mut v = perms.write();
                                            if let Some(i) = v.iter().position(|x| *x == p) { v.remove(i); } else { v.push(p); }
                                        },
                                        span { class: "dxf-kit-switch-text",
                                            span { class: "dxf-gs-perm-title",
                                                strong { {crate::i18n::label(p.label())} }
                                                if owner_only {
                                                    span { class: "dxf-gs-owner", title: crate::i18n::text("Only the owner can grant", &[]),
                                                        {icon(super::icons::CROWN)}
                                                        {crate::i18n::text("Owner only", &[])}
                                                    }
                                                }
                                            }
                                            span { class: "dxf-kit-help", {crate::i18n::label(p.description())} }
                                            if locked {
                                                span { class: "dxf-kit-help", {crate::i18n::text("Only the owner can grant", &[])} }
                                            }
                                        }
                                        span { class: "dxf-kit-switch", aria_hidden: "true" }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "dxf-gs-role-foot",
                    span { class: "dxf-kit-help dxf-gs-grow",
                        if editing_id.is_some() {
                            {crate::i18n::plural("{0} member has this role", "{0} members have this role", held_by)}
                        }
                    }
                    if let Some(rid) = editing_id {
                        button {
                            r#type: "button",
                            class: "dxf-btn-danger",
                            onclick: {
                                let gw = gateway.clone();
                                move |_| {
                                    role_admin::delete(&gw, guild_id, rid);
                                    editing.set(Editing::None);
                                }
                            },
                            {icon(super::icons::TRASH)}
                            {crate::i18n::text("Delete role", &[])}
                        }
                    } else {
                        button {
                            r#type: "button",
                            class: "dxf-btn-quiet",
                            onclick: move |_| editing.set(Editing::None),
                            {crate::i18n::text("Cancel", &[])}
                        }
                    }
                    button {
                        r#type: "button",
                        class: "dxf-cta",
                        disabled: name().trim().is_empty(),
                        onclick: submit,
                        {icon(super::icons::CHECK)}
                        if editing_id.is_some() { {crate::i18n::text("Save role", &[])} } else { {crate::i18n::text("Create role", &[])} }
                    }
                }
            }
        }
        }
        }
    }
}
