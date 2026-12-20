//! The Agents panel (#453): make an agent, try it, run it on this device,
//! and add it to a guild through the same consent every app gets.

use std::collections::{HashMap, HashSet};

use dioxus::html::HasFileData;
use dioxus::prelude::*;

use crate::agent_editor::{Light, LookDraft, light_of};
use crate::agents::{AgentEntry, Agents, Gnome, Preset, ServerRef};
use crate::protocol::{AppManifest, AppsPolicy, ClientMessage, Id, ServerAgentView};
use crate::state::{ServerSession, SessionMode, use_app_state, use_gateway};

const INPUT: &str = "w-full bg-transparent border border-[var(--border)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none transition-colors";
const LABEL: &str =
    "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1";
const BUTTON: &str = "dxf-btn-quiet dxf-btn-sm";
const DANGER: &str = "dxf-btn-danger dxf-btn-sm";

/// A gnome's picture as the webview loads it.
pub(crate) fn gnome_src(g: Gnome) -> String {
    let asset = match g {
        Gnome::Bluebell => asset!("/assets/brand/agent-gnomes/agent-gnome-bluebell.png"),
        Gnome::Violet => asset!("/assets/brand/agent-gnomes/agent-gnome-violet.png"),
        Gnome::Toadstool => asset!("/assets/brand/agent-gnomes/agent-gnome-toadstool.png"),
        Gnome::Seafoam => asset!("/assets/brand/agent-gnomes/agent-gnome-seafoam.png"),
        Gnome::Soot => asset!("/assets/brand/agent-gnomes/agent-gnome-soot.png"),
        Gnome::Ember => asset!("/assets/brand/agent-gnomes/agent-gnome-ember.png"),
        Gnome::Blossom => asset!("/assets/brand/agent-gnomes/agent-gnome-blossom.png"),
        Gnome::Sky => asset!("/assets/brand/agent-gnomes/agent-gnome-sky.png"),
        Gnome::Wine => asset!("/assets/brand/agent-gnomes/agent-gnome-wine.png"),
    };
    asset.to_string()
}

const DIALOG: &str = "dxf-agents";

fn light_name(light: Light) -> &'static str {
    match light {
        Light::Off => "off",
        Light::Busy => "busy",
        Light::On => "on",
        Light::Failed => "failed",
    }
}

/// What a picture shows: an image, or the name's first letter.
#[derive(Clone, PartialEq)]
enum Face {
    Src(String),
    Initial(String),
}

fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

fn device_face(e: &AgentEntry, pictures: &HashMap<String, String>) -> Face {
    if let Some(g) = e.look.avatar.as_deref().and_then(Gnome::wearing) {
        return Face::Src(gnome_src(g));
    }
    pictures
        .get(&e.pubkey)
        .cloned()
        .map(Face::Src)
        .unwrap_or_else(|| Face::Initial(initial(&e.name)))
}

fn server_face(s: &crate::state::AppState, v: &ServerAgentView) -> Face {
    let avatar = s.profile_of(&v.pubkey).and_then(|p| p.avatar.clone());
    if let Some(g) = avatar.as_deref().and_then(Gnome::wearing) {
        return Face::Src(gnome_src(g));
    }
    avatar
        .and_then(|a| s.media_src(&a).map(str::to_string))
        .map(Face::Src)
        .unwrap_or_else(|| Face::Initial(initial(&v.spec.name)))
}

#[component]
fn Pic(face: Face, #[props(default)] light: Option<Light>) -> Element {
    let pic = rsx! {
        span { class: "dxf-ag-pic",
            match face {
                Face::Src(src) => rsx! { img { src, alt: "" } },
                Face::Initial(letter) => rsx! { span { aria_hidden: "true", "{letter}" } },
            }
        }
    };
    match light {
        Some(light) => rsx! {
            span { class: "dxf-ag-avatar",
                {pic}
                span { class: "dxf-ag-dot", "data-light": light_name(light) }
            }
        },
        None => pic,
    }
}

fn icon(svg: &'static str) -> Element {
    rsx! { span { class: "dxf-ico", aria_hidden: "true", dangerous_inner_html: svg } }
}

/// A device agent's line under its name: provider, then model.
fn device_line(e: &AgentEntry) -> String {
    let provider = crate::agent_editor::preset_card(e.preset).0;
    match e.preset {
        Preset::Acp => crate::i18n::text("Coding agent · on this computer", &[]),
        Preset::Forja => provider,
        _ if e.model.trim().is_empty() => provider,
        _ => format!("{provider} · {}", e.model.trim()),
    }
}

fn server_line(v: &ServerAgentView) -> String {
    let provider = crate::agent_editor::preset_card(AgentEntry::from_server(v).preset).0;
    let guilds = crate::i18n::plural("{0} guild", "{0} guilds", v.spec.guilds.len());
    format!("{provider} · {guilds}")
}

fn status_label(light: Light, enabled: bool) -> String {
    let text = match light {
        _ if !enabled => "Paused",
        Light::On => "Online",
        Light::Busy => "Connecting…",
        Light::Failed => "Not running",
        Light::Off => "Not running",
    };
    crate::i18n::text(text, &[])
}

#[derive(Clone, PartialEq)]
enum Pick {
    /// A personal agent by key; empty for a new one.
    Device(String),
    /// A server agent by key; empty for a new one.
    Server(String),
}

/// Mounted at Home's root and a server's: the server half speaks to that server's gateway.
#[component]
pub fn AgentsDialog() -> Element {
    let state = use_app_state();
    let open = use_memo(move || state.read().agents_open);
    let mut was_open = use_signal(|| false);
    use_effect(move || {
        let now = open();
        if now != *was_open.peek() {
            was_open.set(now);
            if now {
                super::focus::remember_opener();
            } else {
                super::focus::restore_opener();
            }
        }
    });
    if !open() {
        return rsx! {};
    }
    rsx! { AgentsBody {} }
}

#[component]
fn AgentsBody() -> Element {
    let mut state = use_app_state();
    let agents = use_context::<Agents>();
    let gateway = use_gateway();
    let mut selected = use_signal(|| None::<Pick>);
    let mut editing = use_signal(|| false);
    let mut menu = use_signal(|| None::<super::shell::At>);
    let mut anchor = super::shell::use_anchor();
    let operator = use_memo(move || {
        let s = state.read();
        s.is_operator && s.server_session() == ServerSession::Live
    });
    use_effect(move || {
        if operator() {
            gateway.send(ClientMessage::FetchServerAgents);
        }
    });
    use_hook(|| super::focus::focus_first(DIALOG));
    let pictures = {
        let agents = agents.clone();
        use_resource(move || {
            let owner = agents.owner.clone();
            let wanted: Vec<(String, String)> = agents
                .list
                .read()
                .iter()
                .filter_map(|e| {
                    let name = e.look.avatar.clone()?;
                    Gnome::wearing(&name)
                        .is_none()
                        .then(|| (e.pubkey.clone(), name))
                })
                .collect();
            async move {
                tokio::task::spawn_blocking(move || {
                    wanted
                        .into_iter()
                        .filter_map(|(key, name)| {
                            let bytes = crate::agents::store::picture(&owner, &name)?;
                            let mime = crate::agent_editor::picture_mime(&bytes)?;
                            Some((key, crate::image_edit::to_data_url(&bytes, mime)))
                        })
                        .collect::<HashMap<String, String>>()
                })
                .await
                .unwrap_or_default()
            }
        })
    };
    let pictures: HashMap<String, String> = pictures.read().clone().unwrap_or_default();

    let list = agents.list.read().clone();
    let runs = agents.runs.read().clone();
    let on_server = if operator() {
        state.read().server_agents.clone()
    } else {
        Vec::new()
    };
    let close = move |_| state.write().agents_open = false;
    let mut start = move |pick: Pick| {
        selected.set(Some(pick));
        editing.set(true);
        menu.set(None);
    };
    let row_current = move |pick: &Pick| selected().as_ref() == Some(pick);
    let server_faces: Vec<Face> = {
        let s = state.read();
        on_server.iter().map(|v| server_face(&s, v)).collect()
    };

    rsx! {
        div {
            class: "dxf-sheet-backdrop dxf-backdrop-in fixed inset-0 z-[60] flex items-center justify-center bg-black/50",
            onclick: close,
            style { {include_str!("../../assets/agents.css")} }
            div {
                id: DIALOG,
                class: "dxf-sheet dxf-modal-in dxf-ag-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "dxf-agents-title",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DIALOG) {
                        state.write().agents_open = false;
                    }
                },
                div { class: "dxf-sheet-heading dxf-ag-head",
                    span { class: "dxf-ag-pic", img { src: gnome_src(Gnome::Bluebell), alt: "" } }
                    div { class: "dxf-ag-head-text",
                        h2 { id: "dxf-agents-title", class: "dxf-ag-display dxf-ag-title", {crate::i18n::text("Agents", &[])} }
                        span { class: "dxf-ag-sub", {crate::i18n::text("AI members that answer when they're mentioned", &[])} }
                    }
                    button {
                        class: "dxf-ag-icon-btn",
                        aria_label: crate::i18n::text("Close", &[]),
                        onclick: close,
                        {icon(super::icons::CLOSE)}
                    }
                }
                div { class: "dxf-sheet-body dxf-ag-body",
                    nav { class: "dxf-sheet-list dxf-ag-list", aria_label: crate::i18n::text("Your agents", &[]),
                        div { class: "dxf-ag-groups",
                            div { class: "dxf-ag-group",
                                div { class: "dxf-ag-group-head",
                                    {icon(super::icons::COMPUTER)}
                                    {crate::i18n::text("On this device", &[])}
                                }
                                if list.is_empty() {
                                    div { class: "dxf-ag-group-empty", {crate::i18n::text("Runs while Gromi is open.", &[])} }
                                }
                                for e in list.iter() {
                                    button {
                                        key: "d-{e.pubkey}",
                                        class: "dxf-ag-row",
                                        aria_current: "{row_current(&Pick::Device(e.pubkey.clone()))}",
                                        onclick: {
                                            let k = e.pubkey.clone();
                                            move |_| {
                                                selected.set(Some(Pick::Device(k.clone())));
                                                editing.set(false);
                                            }
                                        },
                                        Pic { face: device_face(e, &pictures), light: if e.enabled { light_of(&runs, &e.pubkey) } else { Light::Off } }
                                        span { class: "dxf-ag-row-text",
                                            span { class: "dxf-ag-row-name", "{e.name}" }
                                            span { class: "dxf-ag-row-line", {device_line(e)} }
                                            span { class: "dxf-ag-sr", {status_label(light_of(&runs, &e.pubkey), e.enabled)} }
                                        }
                                    }
                                }
                            }
                            if operator() {
                                div { class: "dxf-ag-group",
                                    div { class: "dxf-ag-group-head dxf-only",
                                        {icon(super::icons::SERVER)}
                                        {crate::i18n::text("On this server", &[])}
                                        super::owner_badge::OnlyBadge { only: super::owner_badge::Only::ServerOwner }
                                    }
                                    if on_server.is_empty() {
                                        div { class: "dxf-ag-group-empty", {crate::i18n::text("Stays online when your app is closed.", &[])} }
                                    }
                                    for (v, face) in on_server.iter().zip(server_faces) {
                                        button {
                                            key: "s-{v.pubkey}",
                                            class: "dxf-ag-row",
                                            aria_current: "{row_current(&Pick::Server(v.pubkey.clone()))}",
                                            onclick: {
                                                let k = v.pubkey.clone();
                                                move |_| {
                                                    selected.set(Some(Pick::Server(k.clone())));
                                                    editing.set(false);
                                                }
                                            },
                                            Pic { face, light: if v.online { Light::On } else { Light::Busy } }
                                            span { class: "dxf-ag-row-text",
                                                span { class: "dxf-ag-row-name", "{v.spec.name}" }
                                                span { class: "dxf-ag-row-line", {server_line(v)} }
                                                span { class: "dxf-ag-sr", {status_label(if v.online { Light::On } else { Light::Busy }, true)} }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "dxf-ag-new",
                            button {
                                class: "dxf-cta dxf-btn-lg",
                                aria_haspopup: operator().then_some("menu"),
                                aria_expanded: operator().then(|| menu().is_some().to_string()),
                                onmounted: move |e| anchor.set(Some(e.data())),
                                onclick: move |_| {
                                    if operator() {
                                        super::shell::open_at(anchor, menu, false);
                                    } else {
                                        start(Pick::Device(String::new()));
                                    }
                                },
                                {icon(super::icons::PLUS)}
                                {crate::i18n::text("New agent", &[])}
                            }
                        }
                    }
                    div { class: "dxf-ag-main",
                        match selected() {
                            None => rsx! {
                                EmptyState {
                                    operator: operator(),
                                    on_device: move |_| start(Pick::Device(String::new())),
                                    on_server: move |_| start(Pick::Server(String::new())),
                                }
                            },
                            Some(Pick::Device(k)) => {
                                let chosen = if k.is_empty() {
                                    Some((AgentEntry::draft(), true))
                                } else {
                                    list.iter().find(|e| e.pubkey == k).cloned().map(|e| (e, false))
                                };
                                rsx! {
                                    for (entry, is_new) in chosen.into_iter() {
                                        if is_new || editing() {
                                            AgentEditor {
                                                key: "{entry.pubkey}-{is_new}",
                                                entry,
                                                is_new,
                                                on_saved: move |k: String| {
                                                    selected.set(Some(Pick::Device(k)));
                                                    editing.set(false);
                                                },
                                                on_cancel: move |_| {
                                                    if is_new { selected.set(None) }
                                                    editing.set(false);
                                                },
                                            }
                                        } else {
                                            AgentPage {
                                                key: "page-{entry.pubkey}",
                                                face: device_face(&entry, &pictures),
                                                entry,
                                                on_edit: move |_| editing.set(true),
                                                on_deleted: move |_| selected.set(None),
                                            }
                                        }
                                    }
                                }
                            }
                            Some(Pick::Server(k)) => {
                                let view = on_server.iter().find(|v| v.pubkey == k).cloned();
                                let is_new = k.is_empty();
                                let known = is_new || view.is_some();
                                let face = view.as_ref().map(|v| server_face(&state.read(), v));
                                rsx! {
                                    if is_new || (known && editing()) {
                                        ServerAgentEditor {
                                            key: "server-{k}",
                                            view: view.clone(),
                                            on_done: move |_| {
                                                if is_new { selected.set(None) }
                                                editing.set(false);
                                            },
                                            on_cancel: move |_| {
                                                if is_new { selected.set(None) }
                                                editing.set(false);
                                            },
                                        }
                                    } else if let (Some(view), Some(face)) = (view, face) {
                                        ServerAgentPage {
                                            key: "server-page-{k}",
                                            view,
                                            face,
                                            on_edit: move |_| editing.set(true),
                                            on_deleted: move |_| selected.set(None),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(at) = menu() {
                    super::shell::Menu {
                        id: "dxf-agents-new",
                        at,
                        label: crate::i18n::text("New agent", &[]),
                        on_close: move |_| menu.set(None),
                        button {
                            r#type: "button",
                            role: "menuitem",
                            class: "dxf-menu-item dxf-ag-menu-item",
                            onclick: move |_| start(Pick::Device(String::new())),
                            span { class: "dxf-ag-tile", {icon(super::icons::COMPUTER)} }
                            span { class: "dxf-ag-menu-text",
                                strong { {crate::i18n::text("On this device", &[])} }
                                span { {crate::i18n::text("Uses your API key, which never leaves this device. Runs while Gromi is open.", &[])} }
                            }
                        }
                        button {
                            r#type: "button",
                            role: "menuitem",
                            class: "dxf-menu-item dxf-ag-menu-item",
                            onclick: move |_| start(Pick::Server(String::new())),
                            span { class: "dxf-ag-tile", {icon(super::icons::SERVER)} }
                            span { class: "dxf-ag-menu-text",
                                strong {
                                    {crate::i18n::text("On this server", &[])}
                                    span { class: "dxf-ag-op", {crate::i18n::text("Operator", &[])} }
                                }
                                span { {crate::i18n::text("Stays online when your app is closed. The server keeps the key.", &[])} }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 1a: what an agent is, and a card that starts each kind.
#[component]
fn EmptyState(operator: bool, on_device: EventHandler<()>, on_server: EventHandler<()>) -> Element {
    rsx! {
        div { class: "dxf-ag-empty",
            div { class: "dxf-ag-hero",
                div { class: "dxf-ag-trio", aria_hidden: "true",
                    for g in [Gnome::Bluebell, Gnome::Toadstool, Gnome::Seafoam] {
                        img { key: "{g.id()}", src: gnome_src(g), alt: "" }
                    }
                }
                div { class: "dxf-ag-hero-text",
                    h3 { class: "dxf-ag-display dxf-ag-hero-title", {crate::i18n::text("Give your guild a gnome that thinks", &[])} }
                    p { class: "dxf-ag-hero-line",
                        {crate::i18n::text("An agent answers when someone @mentions it, replies to it, or uses /ask. You choose the AI model it uses and how much it may spend.", &[])}
                    }
                }
            }
            div { class: "dxf-ag-cards",
                div { class: "dxf-ag-card",
                    div { class: "dxf-ag-card-head",
                        span { class: "dxf-ag-tile dxf-ag-tile-lg", {icon(super::icons::COMPUTER)} }
                        h4 { class: "dxf-ag-display dxf-ag-card-title", {crate::i18n::text("On this device", &[])} }
                    }
                    ul {
                        li { {crate::i18n::text("Uses your own API key, which never leaves this device.", &[])} }
                        li { {crate::i18n::text("Online while Gromi is open.", &[])} }
                        li { {crate::i18n::text("A guild admin adds it from that guild's Integrations.", &[])} }
                        li { {crate::i18n::text("Can answer your direct messages.", &[])} }
                    }
                    div { class: "dxf-ag-card-foot",
                        button { class: "dxf-cta dxf-btn-lg", onclick: move |_| on_device.call(()),
                            {icon(super::icons::PLUS)}
                            {crate::i18n::text("Create on this device", &[])}
                        }
                    }
                }
                if operator {
                    div { class: "dxf-ag-card",
                        div { class: "dxf-ag-card-head",
                            span { class: "dxf-ag-tile dxf-ag-tile-lg", {icon(super::icons::SERVER)} }
                            h4 { class: "dxf-ag-display dxf-ag-card-title", {crate::i18n::text("On this server", &[])} }
                            span { class: "dxf-ag-chip dxf-ag-chip-warn", style: "margin-left: auto;",
                                {icon(super::icons::SHIELD)}
                                {crate::i18n::text("You run this server", &[])}
                            }
                        }
                        ul {
                            li { {crate::i18n::text("Runs inside this server, so it stays online when your app is closed.", &[])} }
                            li { {crate::i18n::text("The server keeps its key and never sends it back.", &[])} }
                            li { {crate::i18n::text("You pick which guilds get it, or offer it to other guilds' admins.", &[])} }
                        }
                        div { class: "dxf-ag-card-foot",
                            button { class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| on_server.call(()),
                                {icon(super::icons::PLUS)}
                                {crate::i18n::text("Create on this server", &[])}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `template` with `{0}` drawn in bold, wherever a language puts it.
fn with_bold(template: &str, bold: String) -> Element {
    let full = crate::i18n::text(template, &["\u{1}".to_string()]);
    let (before, after) = full.split_once('\u{1}').unwrap_or((full.as_str(), ""));
    rsx! { span { "{before}" b { "{bold}" } "{after}" } }
}

fn provider_icon(p: Preset) -> &'static str {
    match p {
        Preset::Acp => super::icons::TERMINAL,
        Preset::Forja => super::icons::CPU,
        Preset::Ollama => super::icons::NETWORK,
        _ if p.editable_address() => super::icons::LINK,
        _ => super::icons::KEY,
    }
}

/// The picture the form shows: what was uploaded, else the gnome.
fn draft_face(look: &LookDraft, s: &crate::state::AppState, name: &str) -> Face {
    look.avatar
        .as_deref()
        .and_then(|a| s.media_src(a).map(str::to_string))
        .map(Face::Src)
        .or_else(|| look.gnome.map(|g| Face::Src(gnome_src(g))))
        .unwrap_or_else(|| Face::Initial(initial(name)))
}

fn draft_banner(look: &LookDraft, s: &crate::state::AppState) -> Option<String> {
    look.banner
        .as_deref()
        .and_then(|b| s.media_src(b).map(str::to_string))
        .or_else(|| look.gnome.map(Gnome::banner_url))
}

fn banner_style(src: Option<&str>) -> String {
    src.map(|s| format!("background-image: url(\"{s}\");"))
        .unwrap_or_default()
}

/// A picture or banner picker: a real file input under its own look, and a drop target.
#[component]
fn PickImage(
    shape: crate::features::image_editor::CropShape,
    #[props(into)] label: String,
    #[props(into)] class: String,
    #[props(default)] drop: bool,
    #[props(default)] style: String,
    onpicked: EventHandler<(Option<String>, Option<String>)>,
    children: Element,
) -> Element {
    let mut editing = use_signal(|| None::<String>);
    let mut over = use_signal(|| false);
    let mut take = move |bytes: &[u8], mime: String| {
        if let Err(msg) = crate::features::profiles::check_image(bytes, &mime, shape.input_limit())
        {
            onpicked.call((None, Some(msg)));
            return;
        }
        editing.set(Some(crate::image_edit::to_data_url(bytes, &mime)));
    };
    rsx! {
        if let Some(src) = editing() {
            crate::features::image_editor::ImageEditor {
                src,
                shape,
                on_cancel: move |_| editing.set(None),
                on_apply: move |cropped: String| {
                    editing.set(None);
                    onpicked.call(crate::image_edit::embed_image(cropped));
                },
            }
        }
        label {
            class: "{class}",
            style: "{style}",
            "data-over": "{over}",
            ondragover: move |e: DragEvent| {
                if drop {
                    e.prevent_default();
                    over.set(true);
                }
            },
            ondragleave: move |_| over.set(false),
            ondrop: move |e: DragEvent| {
                if !drop {
                    return;
                }
                e.prevent_default();
                over.set(false);
                let Some(file) = e.files().into_iter().next() else { return };
                match crate::chat_image::read_dropped(&file.path()) {
                    Some(bytes) => {
                        let mime = crate::features::profiles::image_mime(
                            crate::agent_editor::picture_mime(&bytes).map(str::to_string),
                        );
                        take(&bytes, mime);
                    }
                    None => onpicked.call((None, Some(crate::i18n::text("Couldn't read that file.", &[])))),
                }
            },
            {children}
            input {
                class: "dxf-ag-file",
                r#type: "file",
                accept: "image/*",
                aria_label: "{label}",
                onchange: move |evt| {
                    let files = evt.files();
                    spawn(async move {
                        let Some(file) = files.into_iter().next() else { return };
                        match file.read_bytes().await {
                            Ok(bytes) => {
                                let mime = crate::features::profiles::image_mime(file.content_type());
                                take(&bytes, mime);
                            }
                            Err(_) => onpicked.call((None, Some(crate::i18n::text("Couldn't read that file.", &[])))),
                        }
                    });
                },
            }
        }
    }
}

#[component]
fn Section(
    icon_svg: &'static str,
    #[props(into)] title: String,
    #[props(into)] sub: String,
    children: Element,
) -> Element {
    rsx! {
        section { class: "dxf-ag-section", aria_label: "{title}",
            div { class: "dxf-ag-section-head",
                span { class: "dxf-ag-section-icon", {icon(icon_svg)} }
                div { class: "dxf-ag-section-text",
                    h4 { class: "dxf-ag-display dxf-ag-section-title", "{title}" }
                    p { class: "dxf-ag-section-sub", "{sub}" }
                }
            }
            {children}
        }
    }
}

#[component]
fn Stepper(
    #[props(into)] id: String,
    #[props(into)] label: String,
    #[props(default)] hint: Option<String>,
    value: u64,
    min: u64,
    step: u64,
    onchange: EventHandler<u64>,
) -> Element {
    rsx! {
        div { class: "dxf-ag-field",
            label { class: "dxf-ag-label", r#for: "{id}",
                "{label}"
                if let Some(hint) = hint { small { "{hint}" } }
            }
            div { class: "dxf-ag-stepper",
                button {
                    r#type: "button",
                    class: "dxf-ag-step",
                    aria_label: crate::i18n::text("Less", &[]),
                    aria_controls: "{id}",
                    disabled: value <= min,
                    onclick: move |_| onchange.call(value.saturating_sub(step).max(min)),
                    {icon(super::icons::MINUS)}
                }
                input {
                    id: "{id}",
                    class: "dxf-input",
                    inputmode: "numeric",
                    value: "{value}",
                    oninput: move |e| {
                        let digits: String = e.value().chars().filter(char::is_ascii_digit).collect();
                        if let Ok(n) = digits.parse::<u64>() {
                            onchange.call(n);
                        }
                    },
                    onchange: move |_| if value < min { onchange.call(min) },
                }
                button {
                    r#type: "button",
                    class: "dxf-ag-step",
                    aria_label: crate::i18n::text("More", &[]),
                    aria_controls: "{id}",
                    onclick: move |_| onchange.call(value.saturating_add(step)),
                    {icon(super::icons::PLUS)}
                }
            }
        }
    }
}

#[component]
fn Switch(
    #[props(into)] label: String,
    #[props(into)] help: String,
    on: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "dxf-ag-switch-row",
            role: "switch",
            aria_checked: "{on}",
            onclick: move |_| onchange.call(!on),
            span { class: "dxf-ag-switch-text",
                strong { "{label}" }
                span { class: "dxf-ag-help", "{help}" }
            }
            span { class: "dxf-ag-switch", aria_hidden: "true" }
        }
    }
}

/// Everything both kinds of agent are made of, with the preview beside it; the caller
/// owns saving and puts its own section (direct messages, or guilds) in `children`.
#[component]
fn AgentForm(
    form: Signal<AgentEntry>,
    api_key: Signal<String>,
    busy: Signal<bool>,
    error: Signal<Option<String>>,
    look: Signal<LookDraft>,
    key_placeholder: String,
    owner: Option<String>,
    #[props(default)] guild_tokens: Option<Signal<u64>>,
    children: Element,
) -> Element {
    let state = use_app_state();
    let mut form = form;
    let mut api_key = api_key;
    let mut busy = busy;
    let mut error = error;
    let mut look = look;
    let mut models = use_signal(Vec::<String>::new);
    let mut key_shown = use_signal(|| false);
    let mut picture_note = use_signal(|| None::<String>);
    let mut banner_note = use_signal(|| None::<String>);
    let on_device = owner.is_some();
    let f = form.read().clone();
    let draft = look.read().clone();
    let (face, banner) = {
        let s = state.read();
        (draft_face(&draft, &s, &f.name), draft_banner(&draft, &s))
    };
    let disclosed = f.preset.disclosed(&f.base_url);
    let load_models = {
        let owner = owner.clone();
        move |_| {
            let owner = owner.clone();
            spawn(async move {
                busy.set(true);
                error.set(None);
                let draft = form.peek().clone();
                let typed = api_key.peek().clone();
                match crate::agent_editor::models(owner, draft, typed).await {
                    Ok(list) => models.set(list),
                    Err(e) => error.set(Some(e)),
                }
                busy.set(false);
            });
        }
    };
    let key_field = |optional: bool| {
        rsx! {
            div { class: "dxf-ag-field",
                label { class: "dxf-ag-label", r#for: "dxf-ag-key",
                    {crate::i18n::text("API key", &[])}
                    if optional { small { {crate::i18n::text("optional", &[])} } }
                }
                div { class: "dxf-ag-key",
                    input {
                        id: "dxf-ag-key",
                        class: "dxf-input dxf-ag-mono",
                        r#type: if key_shown() { "text" } else { "password" },
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "{key_placeholder}",
                        value: "{api_key}",
                        oninput: move |e| api_key.set(e.value()),
                    }
                    button {
                        r#type: "button",
                        class: "dxf-ag-icon-btn",
                        aria_label: crate::i18n::text("Show the key", &[]),
                        aria_pressed: "{key_shown()}",
                        onclick: move |_| { let shown = key_shown(); key_shown.set(!shown) },
                        {icon(if key_shown() { super::icons::EYE_OFF } else { super::icons::EYE })}
                    }
                }
                span { class: "dxf-ag-note",
                    {icon(super::icons::LOCK)}
                    if on_device {
                        {crate::i18n::text("Stays on this device. Never sent to a Gromi server.", &[])}
                    } else {
                        {crate::i18n::text("Kept by the server. It never sends it back, not even to you.", &[])}
                    }
                }
            }
        }
    };
    let address_field = rsx! {
        div { class: "dxf-ag-field",
            label { class: "dxf-ag-label", r#for: "dxf-ag-address", {crate::i18n::text("Address", &[])} }
            input {
                id: "dxf-ag-address",
                class: "dxf-input dxf-ag-mono",
                placeholder: "http://127.0.0.1:11434/v1",
                value: "{f.base_url}",
                oninput: move |e| form.write().base_url = e.value(),
            }
        }
    };
    let answers = crate::agent_editor::answers_a_day(f.daily_tokens).to_string();

    rsx! {
        div { class: "dxf-ag-cols",
            div { class: "dxf-ag-form",
                div { class: "dxf-ag-identity",
                    div { class: "dxf-ag-portrait",
                        Pic { face: face.clone() }
                        PickImage {
                            shape: crate::features::image_editor::CropShape::Square,
                            label: crate::i18n::text("Upload a picture", &[]),
                            class: "dxf-ag-upload",
                            onpicked: move |(url, n): (Option<String>, Option<String>)| {
                                picture_note.set(n);
                                if url.is_some() {
                                    look.write().avatar = url;
                                }
                            },
                            {icon(super::icons::IMAGE_PLUS)}
                        }
                    }
                    div { class: "dxf-ag-id-fields",
                        div { class: "dxf-ag-field",
                            label { class: "dxf-ag-label", r#for: "dxf-ag-name", {crate::i18n::text("Name", &[])} }
                            input {
                                id: "dxf-ag-name",
                                class: "dxf-input",
                                maxlength: "32",
                                placeholder: crate::i18n::text("Pip, Oracle, Old Gus…", &[]),
                                value: "{f.name}",
                                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                                oninput: move |e| form.write().name = e.value(),
                            }
                        }
                        div { class: "dxf-ag-looks",
                            span { class: "dxf-ag-help", {crate::i18n::text("Default look", &[])} }
                            div { class: "dxf-ag-swatches", role: "group", aria_label: crate::i18n::text("Default gnome", &[]),
                                for g in Gnome::ALL {
                                    button {
                                        key: "{g.id()}",
                                        r#type: "button",
                                        class: "dxf-ag-swatch",
                                        aria_label: crate::i18n::text("{0} gnome", &[g.name().to_string()]),
                                        aria_pressed: "{draft.avatar.is_none() && draft.gnome == Some(g)}",
                                        onclick: move |_| {
                                            let mut w = look.write();
                                            w.gnome = Some(g);
                                            w.avatar = None;
                                        },
                                        img { src: gnome_src(g), alt: "" }
                                    }
                                }
                            }
                            if draft.avatar.is_some() {
                                button {
                                    r#type: "button",
                                    class: "dxf-ag-link",
                                    onclick: move |_| look.write().avatar = None,
                                    {crate::i18n::text("Clear picture", &[])}
                                }
                            }
                        }
                        if let Some(n) = picture_note() {
                            div { class: "dxf-ag-note", style: "color: var(--warn);", "{n}" }
                        }
                    }
                    div { class: "dxf-ag-id-chip",
                        if on_device {
                            span { class: "dxf-ag-chip", {icon(super::icons::COMPUTER)} {crate::i18n::text("Runs on this device", &[])} }
                        } else {
                            span {
                                class: "dxf-ag-chip",
                                title: crate::i18n::text("Runs inside this server, so it stays online when your app is closed. The server keeps its key and never sends it back.", &[]),
                                {icon(super::icons::SERVER)}
                                {crate::i18n::text("Runs inside this server", &[])}
                            }
                        }
                    }
                }

                Section {
                    icon_svg: super::icons::SPARKLES,
                    title: crate::i18n::text("Personality", &[]),
                    sub: crate::i18n::text("Who it is and how it should answer", &[]),
                    label { class: "dxf-ag-sr", r#for: "dxf-ag-prompt", {crate::i18n::text("Instructions", &[])} }
                    textarea {
                        id: "dxf-ag-prompt",
                        class: "dxf-input",
                        rows: "3",
                        style: "min-height: 84px;",
                        placeholder: crate::i18n::text("Who it is and how it should answer.", &[]),
                        value: "{f.prompt}",
                        oninput: move |e| form.write().prompt = e.value(),
                    }
                    div { class: "dxf-ag-chips", role: "group", aria_label: crate::i18n::text("Add to the instructions", &[]),
                        for (label, sentence) in crate::agent_editor::instruction_chips() {
                            button {
                                key: "{label}",
                                r#type: "button",
                                class: "dxf-ag-chip dxf-ag-chip-btn",
                                onclick: move |_| {
                                    let next = crate::agent_editor::add_instruction(&form.peek().prompt, &sentence);
                                    form.write().prompt = next;
                                },
                                {icon(super::icons::PLUS)}
                                "{label}"
                            }
                        }
                    }
                }

                Section {
                    icon_svg: super::icons::CPU,
                    title: crate::i18n::text("Model", &[]),
                    sub: crate::i18n::text("Where its answers come from", &[]),
                    fieldset { class: "dxf-ag-providers",
                        legend { class: "dxf-ag-sr", {crate::i18n::text("Provider", &[])} }
                        div { class: "dxf-ag-provider-grid",
                            for p in Preset::offered(on_device) {
                                label { key: "{p.id()}", class: "dxf-ag-provider",
                                    input {
                                        r#type: "radio",
                                        name: "dxf-ag-provider",
                                        value: p.id(),
                                        checked: p == f.preset,
                                        onchange: move |_| {
                                            let mut w = form.write();
                                            if w.preset != p {
                                                w.preset = p;
                                                if p == Preset::Forja { api_key.set(String::new()); }
                                                w.base_url = p.base_url().into();
                                                w.model = p.default_model().into();
                                                models.set(Vec::new());
                                            }
                                        },
                                    }
                                    span { class: "dxf-ag-provider-name",
                                        {icon(provider_icon(p))}
                                        {crate::agent_editor::preset_card(p).0}
                                    }
                                    span { class: "dxf-ag-provider-blurb", {crate::agent_editor::preset_card(p).1} }
                                }
                            }
                        }
                    }
                    if f.preset == Preset::Acp {
                        div { class: "dxf-ag-field",
                            label { class: "dxf-ag-label", r#for: "dxf-ag-command", {crate::i18n::text("Command", &[])} }
                            input {
                                id: "dxf-ag-command",
                                class: "dxf-input dxf-ag-mono",
                                placeholder: "/usr/local/bin/claude-code-acp",
                                value: "{f.acp_command}",
                                oninput: move |e| form.write().acp_command = e.value(),
                            }
                        }
                        div { class: "dxf-ag-warning", role: "note",
                            p { {crate::i18n::text("This starts a coding agent on this computer, in an empty folder of its own. It is given no file or terminal access by Gromi and every permission it asks for is refused, but it can still read what its own program can.", &[])} }
                            p { {crate::i18n::text("Only you can trigger it: everyone else is ignored, in guilds and in direct messages. Use the program's full path; apps opened from the dock don't see your shell's PATH.", &[])} }
                        }
                    } else if f.preset == Preset::Forja {
                        p { class: "dxf-ag-help", {crate::agents::provider::instructions()} }
                    } else {
                        div { class: "dxf-ag-pair",
                            div { class: "dxf-ag-field",
                                label { class: "dxf-ag-label", r#for: "dxf-ag-model", {crate::i18n::text("Model", &[])} }
                                div { class: "dxf-ag-inline",
                                    input {
                                        id: "dxf-ag-model",
                                        class: "dxf-input dxf-ag-mono",
                                        list: "dxf-agent-models",
                                        value: "{f.model}",
                                        oninput: move |e| form.write().model = e.value(),
                                    }
                                    button {
                                        r#type: "button",
                                        class: "dxf-btn-quiet",
                                        style: "min-height: 42px;",
                                        title: crate::i18n::text("Choose from the provider’s models", &[]),
                                        disabled: busy(),
                                        onclick: load_models,
                                        {icon(super::icons::CHANNEL_LIST)}
                                        {crate::i18n::text("Models", &[])}
                                    }
                                }
                                datalist { id: "dxf-agent-models",
                                    for m in models.read().iter() {
                                        option { key: "{m}", value: "{m}" }
                                    }
                                }
                            }
                            if f.preset.editable_address() {
                                {address_field}
                            } else {
                                {key_field(false)}
                            }
                        }
                        if f.preset.editable_address() {
                            div { class: "dxf-ag-pair", {key_field(true)} }
                        }
                    }
                    div { class: "dxf-ag-notice", role: "note",
                        {icon(super::icons::EYE)}
                        {with_bold(
                            "Members see {0} wherever it’s installed, and under every answer.",
                            format!("“{}”", crate::i18n::text("Sends what it reads to {0}", std::slice::from_ref(&disclosed))),
                        )}
                    }
                }

                Section {
                    icon_svg: super::icons::PIGGY_BANK,
                    title: crate::i18n::text("Budget", &[]),
                    sub: crate::i18n::text("So a busy night doesn't run up the bill", &[]),
                    div { class: "dxf-ag-pair",
                        Stepper {
                            id: "dxf-ag-rate",
                            label: crate::i18n::text("Questions per person per hour", &[]),
                            value: f.per_member_per_hour as u64,
                            min: 1,
                            step: 1,
                            onchange: move |n: u64| form.write().per_member_per_hour = n.min(u32::MAX as u64) as u32,
                        }
                        Stepper {
                            id: "dxf-ag-tokens",
                            label: crate::i18n::text("Tokens per day", &[]),
                            value: f.daily_tokens,
                            min: 1000,
                            step: 10_000,
                            onchange: move |n: u64| form.write().daily_tokens = n,
                        }
                        if let Some(mut guild_tokens) = guild_tokens {
                            Stepper {
                                id: "dxf-ag-guild-tokens",
                                label: crate::i18n::text("Tokens per guild per day", &[]),
                                hint: crate::i18n::text("0 = no limit", &[]),
                                value: guild_tokens(),
                                min: 0,
                                step: 10_000,
                                onchange: move |n: u64| guild_tokens.set(n),
                            }
                        }
                    }
                    p { class: "dxf-ag-help",
                        {crate::i18n::text("About {0} average answers a day. When it runs out, it says so and waits for tomorrow (UTC).", &[answers])}
                    }
                }

                {children}

                Section {
                    icon_svg: super::icons::ID_CARD,
                    title: crate::i18n::text("Profile card", &[]),
                    sub: crate::i18n::text("Picture, banner and bio", &[]),
                    PickImage {
                        shape: crate::features::image_editor::CropShape::Banner,
                        label: crate::i18n::text("Banner · drop or choose", &[]),
                        class: "dxf-ag-banner-drop",
                        drop: true,
                        style: banner_style(banner.as_deref()),
                        onpicked: move |(url, n): (Option<String>, Option<String>)| {
                            banner_note.set(n);
                            if url.is_some() {
                                look.write().banner = url;
                            }
                        },
                        span { class: "dxf-ag-banner-label",
                            {icon(super::icons::IMAGE)}
                            {crate::i18n::text("Banner · drop or choose", &[])}
                        }
                    }
                    if draft.banner.is_some() {
                        button {
                            r#type: "button",
                            class: "dxf-ag-link",
                            style: "align-self: flex-start;",
                            onclick: move |_| look.write().banner = None,
                            {crate::i18n::text("Clear banner", &[])}
                        }
                    }
                    if let Some(n) = banner_note() {
                        div { class: "dxf-ag-note", style: "color: var(--warn);", "{n}" }
                    }
                    label { class: "dxf-ag-sr", r#for: "dxf-ag-bio", {crate::i18n::text("Bio", &[])} }
                    textarea {
                        id: "dxf-ag-bio",
                        class: "dxf-input",
                        rows: "2",
                        maxlength: crate::protocol::MAX_BIO_CHARS as i64,
                        placeholder: crate::i18n::text("Bio on its profile card…", &[]),
                        value: "{draft.bio}",
                        oninput: move |e| look.write().bio = e.value(),
                    }
                    p { class: "dxf-ag-help",
                        {crate::i18n::text("Guilds show this look unless they give the agent one of their own in Integrations.", &[])}
                    }
                }
            }
            aside { class: "dxf-ag-aside", aria_label: crate::i18n::text("Preview", &[]),
                span { class: "dxf-ag-overline", {crate::i18n::text("Profile card preview", &[])} }
                div { class: "dxf-ag-profile",
                    div { class: "dxf-ag-profile-banner", style: banner_style(banner.as_deref()) }
                    div { class: "dxf-ag-profile-body",
                        span { class: "dxf-ag-profile-avatar", Pic { face: face.clone() } }
                        div { class: "dxf-ag-profile-name",
                            span { class: "dxf-ag-display",
                                if f.name.trim().is_empty() { {crate::i18n::text("New agent", &[])} } else { "{f.name}" }
                            }
                            span { class: "dxf-ag-chip dxf-ag-chip-agent", {crate::i18n::text("Agent", &[])} }
                        }
                        if !draft.bio.trim().is_empty() {
                            p { class: "dxf-ag-bio", "{draft.bio.trim()}" }
                        }
                        span { class: "dxf-ag-sends",
                            {icon(super::icons::EYE)}
                            {crate::i18n::text("Sends what it reads to {0}", &[disclosed])}
                        }
                    }
                }
                TryIt { form, api_key, busy, error, owner, face }
            }
        }
    }
}

/// Asks the model straight from this device, with the form as it stands.
#[component]
fn TryIt(
    form: Signal<AgentEntry>,
    api_key: Signal<String>,
    busy: Signal<bool>,
    error: Signal<Option<String>>,
    owner: Option<String>,
    face: Face,
) -> Element {
    let mut busy = busy;
    let mut error = error;
    let identity = use_context::<crate::identity::Identity>();
    let mut input = use_signal(String::new);
    let mut asked = use_signal(|| None::<String>);
    let mut reply = use_signal(|| None::<(String, u64, f32)>);
    let run = move |_: ()| {
        let (owner, me) = (owner.clone(), identity.display_name.clone());
        let question = input.peek().trim().to_string();
        if question.is_empty() || *busy.peek() {
            return;
        }
        spawn(async move {
            busy.set(true);
            error.set(None);
            reply.set(None);
            asked.set(Some(question.clone()));
            input.set(String::new());
            let draft = form.peek().clone();
            let typed = api_key.peek().clone();
            let started = std::time::Instant::now();
            match crate::agent_editor::try_answer(owner, me, draft, typed, question).await {
                Ok(r) => reply.set(Some((r.text, r.tokens, started.elapsed().as_secs_f32()))),
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };
    rsx! {
        section { class: "dxf-ag-try", aria_label: crate::i18n::text("Try it", &[]),
            div { class: "dxf-ag-try-head",
                span { class: "dxf-ag-display", {crate::i18n::text("Try it", &[])} }
                span { {crate::i18n::text("Only you see this", &[])} }
            }
            div { class: "dxf-ag-try-log", aria_live: "polite",
                if let Some(q) = asked() {
                    div { class: "dxf-ag-bubble-me", "{q}" }
                }
                if let Some((text, tokens, secs)) = reply() {
                    div { class: "dxf-ag-bubble-row",
                        Pic { face: face.clone() }
                        div { class: "dxf-ag-bubble-it", "{text}" }
                    }
                    span { class: "dxf-ag-try-meta",
                        {crate::i18n::text("{0} tokens · {1} s · not posted anywhere", &[tokens.to_string(), format!("{secs:.1}")])}
                    }
                } else if busy() && asked().is_some() {
                    div { class: "dxf-ag-bubble-row",
                        Pic { face: face.clone() }
                        div { class: "dxf-ag-bubble-it", "…" }
                    }
                }
            }
            div { class: "dxf-ag-inline",
                label { class: "dxf-ag-sr", r#for: "dxf-ag-try", {crate::i18n::text("Ask something", &[])} }
                input {
                    id: "dxf-ag-try",
                    class: "dxf-input",
                    placeholder: crate::i18n::text("Ask something, as if you mentioned it", &[]),
                    value: "{input}",
                    oninput: move |e| input.set(e.value()),
                    onkeydown: { let run = run.clone(); move |e: KeyboardEvent| if e.key() == Key::Enter { run(()) } },
                }
                button {
                    r#type: "button",
                    class: "dxf-ag-send",
                    aria_label: crate::i18n::text("Send", &[]),
                    disabled: busy(),
                    onclick: { let run = run.clone(); move |_| run(()) },
                    {icon(super::icons::SEND)}
                }
            }
        }
    }
}

/// The pinned bar: what is missing, Cancel, and Create or Save.
#[component]
fn SaveBar(
    hint: Option<String>,
    error: Option<String>,
    is_new: bool,
    busy: bool,
    on_cancel: EventHandler<()>,
    on_save: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "dxf-ag-bar",
            span { class: "dxf-ag-bar-hint", role: "status",
                if let Some(e) = error {
                    span { class: "dxf-ag-error", "{e}" }
                } else if let Some(h) = hint {
                    "{h}"
                }
            }
            button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| on_cancel.call(()),
                {crate::i18n::text("Cancel", &[])}
            }
            button { r#type: "button", class: "dxf-cta dxf-btn-lg", disabled: busy, onclick: move |_| on_save.call(()),
                {icon(super::icons::CHECK)}
                if is_new { {crate::i18n::text("Create agent", &[])} } else { {crate::i18n::text("Save", &[])} }
            }
        }
    }
}

/// 1b: one of mine, made or edited here.
#[component]
fn AgentEditor(
    entry: AgentEntry,
    is_new: bool,
    on_saved: EventHandler<String>,
    on_cancel: EventHandler<()>,
) -> Element {
    let agents = use_context::<Agents>();
    let state = use_app_state();
    let mut form = use_signal(|| entry.clone());
    let mut api_key = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut dm_raw = use_signal(|| entry.dm_allow.join("\n"));
    let mut others_open = use_signal(|| !entry.dm_allow.is_empty());
    let mut look = use_signal(|| LookDraft {
        bio: entry.look.bio.clone(),
        gnome: Some(
            entry
                .look
                .avatar
                .as_deref()
                .and_then(Gnome::wearing)
                .unwrap_or_else(|| {
                    crate::agent_editor::default_gnome(&agents.list.peek(), &state.peek())
                }),
        ),
        ..LookDraft::default()
    });
    use_hook(|| {
        let (owner, saved) = (agents.owner.clone(), entry.look.clone());
        spawn(async move {
            let Ok(loaded) =
                tokio::task::spawn_blocking(move || LookDraft::load(&owner, &saved)).await
            else {
                return;
            };
            let mut draft = look.write();
            draft.avatar = draft.avatar.take().or(loaded.avatar);
            draft.banner = draft.banner.take().or(loaded.banner);
            draft.gnome = loaded.gnome.or(draft.gnome);
        });
    });

    let f = form.read().clone();
    let save = {
        let agents = agents.clone();
        move |_| {
            let agents = agents.clone();
            spawn(async move {
                let typed = api_key.peek().trim().to_string();
                let next = match crate::agent_editor::prepare(
                    &form.peek(),
                    &dm_raw.peek(),
                    &typed,
                    is_new,
                ) {
                    Ok(next) => next,
                    Err(problem) => {
                        error.set(Some(problem));
                        return;
                    }
                };
                busy.set(true);
                error.set(None);
                let draft = look.peek().clone();
                match crate::agent_editor::commit(&agents, next, typed, is_new, draft).await {
                    Ok(next) => {
                        api_key.set(String::new());
                        form.set(next.clone());
                        on_saved.call(next.pubkey);
                    }
                    Err(e) => error.set(Some(e)),
                }
                busy.set(false);
            });
        }
    };
    let key_placeholder = crate::agent_editor::key_placeholder(is_new, f.preset);
    let hint = f.problem(!api_key.read().trim().is_empty() || !is_new);

    rsx! {
        div { class: "dxf-ag-editor",
            AgentForm { form, api_key, busy, error, look, key_placeholder, owner: Some(agents.owner.clone()),
                Section {
                    icon_svg: super::icons::MAIL,
                    title: crate::i18n::text("Direct messages", &[]),
                    sub: crate::i18n::text("Optional", &[]),
                    Switch {
                        label: crate::i18n::text("Answer my direct messages", &[]),
                        help: crate::i18n::text("It reads and answers over your DM relays while this app is open, and ignores everyone else.", &[]),
                        on: f.answer_dms,
                        onchange: move |on: bool| form.write().answer_dms = on,
                    }
                    if f.answer_dms {
                        button {
                            r#type: "button",
                            class: "dxf-ag-disclose",
                            aria_expanded: "{others_open()}",
                            aria_controls: "dxf-ag-allow",
                            onclick: move |_| { let open = others_open(); others_open.set(!open) },
                            {icon(super::icons::CHEVRON_RIGHT)}
                            {crate::i18n::text("Also answer these people (one key per line)", &[])}
                        }
                        if others_open() {
                            label { class: "dxf-ag-sr", r#for: "dxf-ag-allow", {crate::i18n::text("Others it answers, one key per line", &[])} }
                            textarea {
                                id: "dxf-ag-allow",
                                class: "dxf-input dxf-ag-mono",
                                rows: "3",
                                placeholder: "npub1…",
                                value: "{dm_raw}",
                                oninput: move |e| dm_raw.set(e.value()),
                            }
                        }
                    }
                }
            }
            SaveBar {
                hint,
                error: error(),
                is_new,
                busy: busy(),
                on_cancel: move |_| on_cancel.call(()),
                on_save: save,
            }
        }
    }
}

/// 1c: an agent the operator runs in the server (#454). Its key goes up once
/// and never comes back; the server answers with `ServerAgents`.
#[component]
fn ServerAgentEditor(
    view: Option<ServerAgentView>,
    on_done: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let agents = use_context::<Agents>();
    let is_new = view.is_none();
    let form = use_signal(|| {
        view.as_ref()
            .map(AgentEntry::from_server)
            .unwrap_or_else(AgentEntry::draft)
    });
    let mut guilds = use_signal(|| {
        view.as_ref()
            .map(|v| v.spec.guilds.clone())
            .unwrap_or_default()
    });
    let mut offered = use_signal(|| view.as_ref().is_some_and(|v| v.spec.offered));
    let guild_tokens = use_signal(|| view.as_ref().map_or(0, |v| v.spec.guild_daily_tokens));
    let mut api_key = use_signal(String::new);
    let busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    // What the server holds; a save sends the look only when it moved from this.
    let worn = use_signal(|| crate::agent_editor::worn_look(&state.peek(), view.as_ref()));
    let look = use_signal(|| {
        let worn = worn.peek().clone();
        LookDraft {
            gnome: worn.gnome.or_else(|| {
                Some(crate::agent_editor::default_gnome(
                    &agents.list.peek(),
                    &state.peek(),
                ))
            }),
            ..worn
        }
    });

    let manageable: Vec<(Id, String, usize)> = {
        let s = state.read();
        crate::agent_editor::manageable_guilds(&s)
            .into_iter()
            .map(|(id, name)| {
                let members = s.members.iter().filter(|m| m.guild_id == id).count();
                (id, name, members)
            })
            .collect()
    };
    let pubkey = view.as_ref().map(|v| v.pubkey.clone());
    let save = {
        let (gateway, pubkey) = (gateway.clone(), pubkey.clone());
        move |_| {
            let message = crate::agent_editor::server_save(
                pubkey.clone(),
                &form.peek(),
                guilds.peek().clone(),
                *offered.peek(),
                *guild_tokens.peek(),
                &api_key.peek(),
                is_new,
                look.peek()
                    .differs(&worn.peek())
                    .then(|| look.peek().wire()),
            );
            let message = match message {
                Ok(message) => message,
                Err(problem) => {
                    error.set(Some(problem));
                    return;
                }
            };
            error.set(None);
            gateway.send(message);
            let mut worn = worn;
            worn.set(look.peek().clone());
            api_key.set(String::new());
            on_done.call(());
        }
    };
    let key_placeholder = crate::agent_editor::server_key_placeholder(view.as_ref());
    let hint = form
        .read()
        .problem(!api_key.read().trim().is_empty() || !is_new)
        .or_else(|| {
            is_new.then(|| {
                crate::i18n::text(
                    "The key is sent to the server once, when you create it",
                    &[],
                )
            })
        });

    rsx! {
        div { class: "dxf-ag-editor",
            AgentForm { form, api_key, busy, error, look, key_placeholder, owner: None, guild_tokens: Some(guild_tokens),
                Section {
                    icon_svg: super::icons::GLOBE,
                    title: crate::i18n::text("Where it's available", &[]),
                    sub: crate::i18n::text("Guilds on this server", &[]),
                    for (id, name, members) in manageable.iter().cloned() {
                        label { key: "{id}", class: "dxf-ag-guild",
                            input {
                                r#type: "checkbox",
                                checked: guilds.read().contains(&id),
                                onchange: move |e| {
                                    let mut g = guilds.write();
                                    g.retain(|x| *x != id);
                                    if e.checked() {
                                        g.push(id);
                                    }
                                },
                            }
                            span { class: "dxf-ag-guild-text",
                                span { "{name}" }
                                if members > 0 {
                                    span { {crate::i18n::plural("{0} member", "{0} members", members)} }
                                }
                            }
                        }
                    }
                    p { class: "dxf-ag-help", {crate::i18n::text("Only guilds you manage are listed.", &[])} }
                    Switch {
                        label: crate::i18n::text("Offer it to other guilds' admins", &[]),
                        help: crate::i18n::text("They see it under “Offered by this server” in Integrations and can add it themselves.", &[]),
                        on: offered(),
                        onchange: move |on: bool| offered.set(on),
                    }
                }
            }
            SaveBar {
                hint,
                error: error(),
                is_new,
                busy: busy(),
                on_cancel: move |_| on_cancel.call(()),
                on_save: save,
            }
        }
    }
}

/// 38, 12k, 1.5M: a token count at a glance.
fn compact(n: u64) -> String {
    let short = |v: f64, unit: &str| {
        let s = if v < 10.0 {
            format!("{v:.1}")
        } else {
            format!("{v:.0}")
        };
        format!("{}{unit}", s.trim_end_matches(".0"))
    };
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => short(n as f64 / 1_000.0, "k"),
        _ => short(n as f64 / 1_000_000.0, "M"),
    }
}

fn status_chip(light: Light, enabled: bool) -> Element {
    let class = match light {
        _ if !enabled => "dxf-ag-chip dxf-ag-chip-off",
        Light::On => "dxf-ag-chip dxf-ag-chip-ok",
        Light::Busy => "dxf-ag-chip dxf-ag-chip-warn",
        Light::Failed => "dxf-ag-chip dxf-ag-chip-bad",
        Light::Off => "dxf-ag-chip dxf-ag-chip-off",
    };
    rsx! {
        span { class,
            span { class: "dxf-ag-dot", style: "position: static; border: 0;", "data-light": light_name(if enabled { light } else { Light::Off }) }
            {status_label(light, enabled)}
        }
    }
}

/// 1d: one of mine, as it runs.
#[component]
fn AgentPage(
    entry: AgentEntry,
    face: Face,
    on_edit: EventHandler<()>,
    on_deleted: EventHandler<()>,
) -> Element {
    let agents = use_context::<Agents>();
    let nostr = try_use_context::<crate::nostr::service::NostrTx>();
    let mut state = use_app_state();
    let mut error = use_signal(|| None::<String>);
    let mut confirm_delete = use_signal(|| false);
    let mut tick = use_signal(|| 0u32);
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            *tick.write() += 1;
        }
    });
    let _ = tick();
    let runs = agents.runs.read().clone();
    let spent = agents.spent_today(&entry.pubkey);
    let key = entry.pubkey.clone();
    let light = light_of(&runs, &key);
    let mut places: Vec<ServerRef> = Vec::new();
    if entry.answer_dms {
        places.push(ServerRef::Dms);
    }
    places.extend(entry.servers.iter().cloned());
    let total: u64 = spent.values().sum();
    let busiest = spent.values().copied().max().unwrap_or(0);
    let share = (busiest as f64 / entry.daily_tokens.max(1) as f64 * 100.0).min(100.0);

    let set_enabled = {
        let (agents, key) = (agents.clone(), key.clone());
        move |enabled: bool| {
            if let Err(e) = crate::agent_editor::set_enabled(&agents, &key, enabled) {
                error.set(Some(e));
            }
        }
    };
    let stop = {
        let (agents, key) = (agents.clone(), key.clone());
        move |place: ServerRef| {
            let done = if place == ServerRef::Dms {
                crate::agent_editor::stop_dms(&agents, &key)
            } else {
                crate::agent_editor::remove_server(&agents, &key, &place)
            };
            if let Err(e) = done {
                error.set(Some(e));
            }
        }
    };
    let delete = {
        let (agents, key) = (agents.clone(), key.clone());
        move |_| {
            if let Err(e) = crate::agent_editor::delete(&agents, &key) {
                error.set(Some(e));
                return;
            }
            on_deleted.call(());
        }
    };
    let dm_line = if entry.dm_allow.is_empty() {
        crate::i18n::text("Only you", &[])
    } else {
        crate::i18n::plural(
            "You, and {0} person you added",
            "You, and {0} people you added",
            entry.dm_allow.len(),
        )
    };

    rsx! {
        div { class: "dxf-ag-page",
            div { class: "dxf-ag-page-head",
                Pic { face }
                div { class: "dxf-ag-page-who",
                    div { class: "dxf-ag-page-name",
                        h3 { class: "dxf-ag-display", "{entry.name}" }
                        {status_chip(light, entry.enabled)}
                    }
                    span { class: "dxf-ag-page-line",
                        {format!("{} · {}", device_line(&entry), crate::i18n::text("runs on this device", &[]))}
                    }
                }
                div { class: "dxf-ag-actions",
                    if entry.answer_dms {
                        button {
                            r#type: "button",
                            class: "dxf-btn-quiet dxf-btn-lg",
                            onclick: {
                                let (nostr, peer) = (nostr.clone(), key.clone());
                                move |_| {
                                    if let Some(n) = &nostr {
                                        n.send(crate::nostr::service::NostrCmd::Open { peer: peer.clone() });
                                    }
                                    state.write().agents_open = false;
                                }
                            },
                            {icon(super::icons::CHAT)}
                            {crate::i18n::text("Message it", &[])}
                        }
                    }
                    if entry.enabled {
                        button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: { let mut set = set_enabled.clone(); move |_| set(false) },
                            {icon(super::icons::PAUSE)}
                            {crate::i18n::text("Pause", &[])}
                        }
                    } else {
                        button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: { let mut set = set_enabled.clone(); move |_| set(true) },
                            {icon(super::icons::PLAY)}
                            {crate::i18n::text("Resume", &[])}
                        }
                    }
                    button { r#type: "button", class: "dxf-cta dxf-btn-lg", onclick: move |_| on_edit.call(()),
                        {icon(super::icons::PENCIL)}
                        {crate::i18n::text("Edit", &[])}
                    }
                }
            }
            if let Some(e) = error() {
                div { class: "dxf-ag-error", role: "alert", "{e}" }
            }
            div { class: "dxf-ag-tiles",
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display", {compact(total)} }
                    span { {crate::i18n::text("tokens used today", &[])} }
                }
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display", {compact(entry.daily_tokens)} }
                    span { {crate::i18n::text("tokens a day for each place", &[])} }
                }
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display", "{places.len()}" }
                    span { {crate::i18n::text("places it answers", &[])} }
                }
            }
            div { class: "dxf-ag-field",
                div {
                    class: "dxf-ag-meter",
                    role: "meter",
                    aria_label: crate::i18n::text("The busiest place's share of today's budget", &[]),
                    aria_valuemin: "0",
                    aria_valuemax: "{entry.daily_tokens}",
                    aria_valuenow: "{busiest}",
                    span { style: "width: {share:.1}%;" }
                }
                span { class: "dxf-ag-small",
                    {crate::i18n::text("Resets at midnight UTC · {0} questions per person per hour", &[entry.per_member_per_hour.to_string()])}
                }
            }
            div { class: "dxf-ag-box",
                div { class: "dxf-ag-box-head",
                    h4 { class: "dxf-ag-display", {crate::i18n::text("Where it answers", &[])} }
                    span { class: "dxf-ag-help", {crate::i18n::text("Add it to another guild from that guild’s Integrations", &[])} }
                }
                if places.is_empty() {
                    div { class: "dxf-ag-box-empty", {crate::i18n::text("Nowhere yet. Open a guild's Integrations to add it there.", &[])} }
                }
                for place in places.iter().cloned() {
                    {
                        let run = runs.get(&(key.clone(), place.clone()));
                        let used = spent.get(&place).copied().unwrap_or(0);
                        let (glyph, title, detail) = if place == ServerRef::Dms {
                            (super::icons::MAIL, crate::i18n::text("Your direct messages", &[]), dm_line.clone())
                        } else {
                            (super::icons::SERVER, place.label(), String::new())
                        };
                        let status = crate::agent_editor::describe(run);
                        let line = [detail, status, crate::i18n::text("{0} of {1} tokens today", &[compact(used), compact(entry.daily_tokens)])]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        rsx! {
                            div { key: "{place.label()}", class: "dxf-ag-place",
                                span { class: "dxf-ag-place-icon",
                                    {icon(glyph)}
                                    span { class: "dxf-ag-dot", "data-light": light_name(crate::agent_editor::run_light(run)) }
                                }
                                span { class: "dxf-ag-place-text",
                                    span { "{title}" }
                                    span { "{line}" }
                                }
                                button {
                                    r#type: "button",
                                    class: "dxf-btn-quiet",
                                    onclick: { let mut stop = stop.clone(); let p = place.clone(); move |_| stop(p.clone()) },
                                    {crate::i18n::text("Stop here", &[])}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "dxf-ag-delete",
                span { class: "dxf-ag-delete-text",
                    strong { {crate::i18n::text("Delete {0}", &[entry.name.clone()])} }
                    span { class: "dxf-ag-help",
                        {crate::i18n::text("Its keys are erased from this device. Guilds that installed it keep it until an admin uninstalls it.", &[])}
                    }
                }
                if confirm_delete() {
                    button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| confirm_delete.set(false),
                        {crate::i18n::text("Cancel", &[])}
                    }
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", onclick: delete,
                        {icon(super::icons::TRASH)}
                        {crate::i18n::text("Delete for good", &[])}
                    }
                } else {
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", onclick: move |_| confirm_delete.set(true),
                        {icon(super::icons::TRASH)}
                        {crate::i18n::text("Delete", &[])}
                    }
                }
            }
        }
    }
}

/// 1d for an agent the operator runs in the server.
#[component]
fn ServerAgentPage(
    view: ServerAgentView,
    face: Face,
    on_edit: EventHandler<()>,
    on_deleted: EventHandler<()>,
) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut confirm_delete = use_signal(|| false);
    let light = if view.online { Light::On } else { Light::Busy };
    let status = crate::agent_editor::server_status(Some(&view)).unwrap_or_default();
    let entry = AgentEntry::from_server(&view);
    let model_line = {
        let provider = crate::agent_editor::preset_card(entry.preset).0;
        let model = view.spec.model.trim();
        let head = if model.is_empty() {
            provider
        } else {
            format!("{provider} · {model}")
        };
        format!(
            "{head} · {}",
            crate::i18n::text("runs inside this server", &[])
        )
    };
    let guilds: Vec<(Id, String)> = {
        let s = state.read();
        view.spec
            .guilds
            .iter()
            .map(|id| {
                let name = s
                    .guilds
                    .iter()
                    .find(|g| g.id == *id)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| id.to_string());
                (*id, name)
            })
            .collect()
    };
    let delete = {
        let (gateway, pubkey) = (gateway.clone(), view.pubkey.clone());
        move |_| {
            gateway.send(ClientMessage::DeleteServerAgent {
                pubkey: pubkey.clone(),
            });
            on_deleted.call(());
        }
    };
    rsx! {
        div { class: "dxf-ag-page",
            div { class: "dxf-ag-page-head",
                Pic { face }
                div { class: "dxf-ag-page-who",
                    div { class: "dxf-ag-page-name",
                        h3 { class: "dxf-ag-display", "{view.spec.name}" }
                        span { class: if view.online { "dxf-ag-chip dxf-ag-chip-ok" } else { "dxf-ag-chip dxf-ag-chip-warn" },
                            span { class: "dxf-ag-dot", style: "position: static; border: 0;", "data-light": light_name(light) }
                            "{status}"
                        }
                    }
                    span { class: "dxf-ag-page-line", "{model_line}" }
                }
                div { class: "dxf-ag-actions",
                    button { r#type: "button", class: "dxf-cta dxf-btn-lg", onclick: move |_| on_edit.call(()),
                        {icon(super::icons::PENCIL)}
                        {crate::i18n::text("Edit", &[])}
                    }
                }
            }
            p { class: "dxf-ag-help",
                {crate::i18n::text("Runs inside this server, so it stays online when your app is closed. The server keeps its key and never sends it back.", &[])}
            }
            div { class: "dxf-ag-tiles",
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display", {compact(view.spec.daily_tokens)} }
                    span { {crate::i18n::text("tokens a day", &[])} }
                }
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display",
                        if view.spec.guild_daily_tokens > 0 { {compact(view.spec.guild_daily_tokens)} } else { "—" }
                    }
                    span { {crate::i18n::text("tokens per guild per day", &[])} }
                }
                div { class: "dxf-ag-stat",
                    span { class: "dxf-ag-display", "{guilds.len()}" }
                    span { {crate::i18n::text("guilds it answers in", &[])} }
                }
            }
            span { class: "dxf-ag-small",
                {crate::i18n::text("Resets at midnight UTC · {0} questions per person per hour", &[view.spec.per_member_per_hour.to_string()])}
            }
            div { class: "dxf-ag-box",
                div { class: "dxf-ag-box-head",
                    h4 { class: "dxf-ag-display", {crate::i18n::text("Where it's available", &[])} }
                    if view.spec.offered {
                        span { class: "dxf-ag-chip dxf-ag-chip-warn", {crate::i18n::text("Offered to other guilds' admins", &[])} }
                    }
                }
                if guilds.is_empty() {
                    div { class: "dxf-ag-box-empty", {crate::i18n::text("In no guild yet. Edit it to pick guilds, or offer it to other guilds' admins.", &[])} }
                }
                for (id, name) in guilds {
                    div { key: "{id}", class: "dxf-ag-place",
                        span { class: "dxf-ag-place-icon", {icon(super::icons::USERS)} }
                        span { class: "dxf-ag-place-text", span { "{name}" } }
                        button {
                            r#type: "button",
                            class: "dxf-btn-quiet",
                            onclick: {
                                let (gateway, view) = (gateway.clone(), view.clone());
                                move |_| gateway.send(crate::agent_editor::server_without_guild(&view, id))
                            },
                            {crate::i18n::text("Stop here", &[])}
                        }
                    }
                }
            }
            div { class: "dxf-ag-delete",
                span { class: "dxf-ag-delete-text",
                    strong { {crate::i18n::text("Delete {0}", &[view.spec.name.clone()])} }
                    span { class: "dxf-ag-help",
                        {crate::i18n::text("The server stops it, uninstalls it from every guild and erases its key.", &[])}
                    }
                }
                if confirm_delete() {
                    button { r#type: "button", class: "dxf-btn-quiet dxf-btn-lg", onclick: move |_| confirm_delete.set(false),
                        {crate::i18n::text("Cancel", &[])}
                    }
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", onclick: delete,
                        {icon(super::icons::TRASH)}
                        {crate::i18n::text("Delete for good", &[])}
                    }
                } else {
                    button { r#type: "button", class: "dxf-btn-danger dxf-btn-lg", onclick: move |_| confirm_delete.set(true),
                        {icon(super::icons::TRASH)}
                        {crate::i18n::text("Delete", &[])}
                    }
                }
            }
        }
    }
}

/// In a guild's Integrations: one's own agents, installed through the same consent as any app.
#[component]
pub fn MyAgentsSection(guild_id: Id) -> Element {
    let mut state = use_app_state();
    let agents = use_context::<Agents>();
    let mode = try_use_context::<SessionMode>();
    let mut consent = use_signal(|| None::<(String, AppManifest, String)>);
    let mut error = use_signal(|| None::<String>);

    let here = crate::agents::current_server(mode.as_ref(), &state.read());
    let installed: HashSet<String> = state
        .read()
        .integrations
        .get(&guild_id)
        .map(|bots| bots.iter().map(|b| b.bot_pubkey.clone()).collect())
        .unwrap_or_default();
    let list = agents.list.read().clone();

    rsx! {
        div {
            div { class: "flex items-center mb-1.5",
                div { class: "flex-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]",
                    {crate::i18n::text("Your agents", &[])}
                }
                button {
                    class: "text-[10px] text-[var(--accent-strong)] hover:underline",
                    onclick: move |_| state.write().agents_open = true,
                    {crate::i18n::text("Manage", &[])}
                }
            }
            if list.is_empty() {
                div { class: "text-xs text-[var(--text-dim)] py-1",
                    {crate::i18n::text("You have no agents yet.", &[])}
                }
            }
            for e in list.iter().cloned() {
                div { key: "{e.pubkey}", class: "flex items-center gap-2 py-1",
                    div { class: "flex-1 min-w-0",
                        div { class: "text-xs text-[var(--text)] truncate", "{e.name}" }
                        div { class: "text-[10px] text-[var(--text-dim)] truncate", "{e.model}" }
                    }
                    if installed.contains(&e.pubkey) {
                        span { class: "text-[10px] text-[var(--text-dim)]", {crate::i18n::text("Installed", &[])} }
                    } else {
                        button {
                            class: BUTTON,
                            disabled: here.is_none(),
                            onclick: {
                                let owner = agents.owner.clone();
                                move |_| {
                                    let (owner, entry) = (owner.clone(), e.clone());
                                    spawn(async move {
                                        error.set(None);
                                        let signed = tokio::task::spawn_blocking(move || {
                                            crate::agent_editor::sign_for_consent(&owner, &entry)
                                        })
                                        .await
                                        .map_err(|e| e.to_string())
                                        .and_then(|r| r);
                                        match signed {
                                            Ok(c) => consent.set(Some(c)),
                                            Err(e) => error.set(Some(e)),
                                        }
                                    });
                                }
                            },
                            {crate::i18n::text("Add here", &[])}
                        }
                    }
                }
            }
            if let Some(e) = error() {
                div { class: "text-[11px] text-[var(--danger)]", "{e}" }
            }
            if let Some((bot_pubkey, manifest, event)) = consent() {
                super::integrations::AppConsent {
                    guild_id,
                    bot_pubkey: bot_pubkey.clone(),
                    manifest,
                    event,
                    on_done: {
                        let agents = agents.clone();
                        let here = here.clone();
                        move |_| {
                            consent.set(None);
                            if let Err(e) = crate::agent_editor::added_here(&agents, &bot_pubkey, here.clone()) {
                                error.set(Some(e));
                            }
                        }
                    },
                }
            }
        }
    }
}

/// The operator's levers over every guild's apps (#455, trap 39).
#[component]
pub fn ServerAppsPanel() -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut approve_input = use_signal(String::new);
    let mut ban_input = use_signal(String::new);
    {
        let gateway = gateway.clone();
        use_hook(move || gateway.send(ClientMessage::FetchServerApps));
    }
    let Some(apps) = state.read().server_apps.clone() else {
        return rsx! {
            div { class: "text-xs text-[var(--text-dim)]", {crate::i18n::text("Loading…", &[])} }
        };
    };
    let set_policy = {
        let gateway = gateway.clone();
        move |policy: AppsPolicy| gateway.send(ClientMessage::SetAppsPolicy { policy })
    };
    let approve = {
        let gateway = gateway.clone();
        move |pubkey: String, approved: bool| {
            gateway.send(ClientMessage::SetAppApproved { pubkey, approved })
        }
    };
    let ban = {
        let gateway = gateway.clone();
        move |pubkey: String, banned: bool| {
            gateway.send(ClientMessage::SetAppBanned { pubkey, banned })
        }
    };
    let choices = [
        (
            AppsPolicy::Open,
            crate::i18n::text("Guild admins install any app", &[]),
        ),
        (
            AppsPolicy::Approved,
            crate::i18n::text("Only apps I approve", &[]),
        ),
        (AppsPolicy::Off, crate::i18n::text("No apps", &[])),
    ];
    rsx! {
        div { class: "space-y-4",
            div {
                div { class: LABEL, {crate::i18n::text("Who may install apps", &[])} }
                for (policy, label) in choices {
                    label { key: "{label}", class: "flex items-center gap-2 py-0.5 text-xs text-[var(--text)]",
                        input {
                            r#type: "radio",
                            name: "dxf-apps-policy",
                            checked: apps.policy == policy,
                            onchange: { let set = set_policy.clone(); move |_| set(policy) },
                        }
                        "{label}"
                    }
                }
                div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                    {crate::i18n::text("Your own installs and the agents you offer are never blocked. Changing this removes nothing already installed.", &[])}
                }
            }
            div {
                div { class: LABEL, {crate::i18n::text("Approved apps", &[])} }
                for key in apps.approved.iter().cloned() {
                    div { key: "a-{key}", class: "flex items-center gap-2 py-0.5",
                        span { class: "flex-1 font-mono text-[10px] text-[var(--text)] truncate", "{key}" }
                        button {
                            class: "text-[10px] text-[var(--text-dim)] hover:text-[var(--danger)]",
                            onclick: { let approve = approve.clone(); let k = key.clone(); move |_| approve(k.clone(), false) },
                            {crate::i18n::text("Remove", &[])}
                        }
                    }
                }
                div { class: "flex gap-1.5 mt-1",
                    input {
                        class: "{INPUT} font-mono",
                        placeholder: crate::i18n::text("App key (npub or hex)", &[]),
                        value: "{approve_input}",
                        oninput: move |e| approve_input.set(e.value()),
                    }
                    button {
                        class: BUTTON,
                        onclick: { let approve = approve.clone(); move |_| {
                            let raw = approve_input.peek().clone();
                            if let Ok(key) = crate::identity::pubkey_from_input(&raw) {
                                approve(key, true);
                                approve_input.set(String::new());
                            }
                        } },
                        {crate::i18n::text("Approve", &[])}
                    }
                }
            }
            div {
                div { class: LABEL, {crate::i18n::text("Banned apps", &[])} }
                for key in apps.banned.iter().cloned() {
                    div { key: "b-{key}", class: "flex items-center gap-2 py-0.5",
                        span { class: "flex-1 font-mono text-[10px] text-[var(--text)] truncate", "{key}" }
                        button {
                            class: "text-[10px] text-[var(--text-dim)] hover:text-[var(--accent-strong)]",
                            onclick: { let ban = ban.clone(); let k = key.clone(); move |_| ban(k.clone(), false) },
                            {crate::i18n::text("Lift ban", &[])}
                        }
                    }
                }
                div { class: "flex gap-1.5 mt-1",
                    input {
                        class: "{INPUT} font-mono",
                        placeholder: crate::i18n::text("App key (npub or hex)", &[]),
                        value: "{ban_input}",
                        oninput: move |e| ban_input.set(e.value()),
                    }
                    button {
                        class: DANGER,
                        onclick: { let ban = ban.clone(); move |_| {
                            let raw = ban_input.peek().clone();
                            if let Ok(key) = crate::identity::pubkey_from_input(&raw) {
                                ban(key, true);
                                ban_input.set(String::new());
                            }
                        } },
                        {crate::i18n::text("Ban", &[])}
                    }
                }
                div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                    {crate::i18n::text("A ban removes the app from every guild on this server and stops it being installed again.", &[])}
                }
            }
            div {
                div { class: LABEL, {crate::i18n::text("Installed in every guild", &[])} }
                if apps.installs.is_empty() {
                    div { class: "text-[11px] text-[var(--text-dim)]", {crate::i18n::text("No guild has installed an app.", &[])} }
                }
                for item in apps.installs.iter().cloned() {
                    div { key: "{item.install.guild_id}-{item.install.bot_pubkey}", class: "flex items-center gap-2 py-0.5",
                        div { class: "flex-1 min-w-0",
                            div { class: "text-xs text-[var(--text)] truncate",
                                "{item.install.name}"
                                if item.install.app.as_ref().is_some_and(|a| a.agent.is_some()) {
                                    span { class: "ml-1.5 text-[9px] font-bold uppercase text-[var(--warn)]", {crate::i18n::text("AI", &[])} }
                                }
                            }
                            div { class: "text-[10px] text-[var(--text-dim)] truncate", "{item.guild_name}" }
                        }
                        button {
                            class: "text-[10px] text-[var(--text-dim)] hover:text-[var(--danger)]",
                            onclick: { let ban = ban.clone(); let k = item.install.bot_pubkey.clone(); move |_| ban(k.clone(), true) },
                            {crate::i18n::text("Ban", &[])}
                        }
                    }
                }
            }
        }
    }
}

/// In a guild's Integrations: server agents the operator offers to every guild.
#[component]
pub fn OfferedAgentsSection(guild_id: Id) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut looked_up = use_signal(|| None::<String>);
    {
        let gateway = gateway.clone();
        use_hook(move || gateway.send(ClientMessage::FetchOfferedAgents));
    }
    let consent = use_memo(move || {
        let key = looked_up()?;
        let json = state
            .read()
            .app_manifest_events
            .get(&key)
            .cloned()
            .flatten()?;
        let manifest = super::integrations::read_manifest(&json, &key).ok()?;
        Some((key, manifest, json))
    });
    let installed: HashSet<String> = state
        .read()
        .integrations
        .get(&guild_id)
        .map(|bots| bots.iter().map(|b| b.bot_pubkey.clone()).collect())
        .unwrap_or_default();
    let offered = state.read().offered_agents.clone();
    if offered.is_empty() {
        return rsx! {};
    }
    rsx! {
        div {
            div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                {crate::i18n::text("Offered by this server", &[])}
            }
            for a in offered.iter().cloned() {
                div { key: "{a.pubkey}", class: "flex items-center gap-2 py-1",
                    div { class: "flex-1 min-w-0",
                        div { class: "text-xs text-[var(--text)] truncate", "{a.name}" }
                        div { class: "text-[10px] text-[var(--text-dim)] truncate",
                            if a.guild_daily_tokens > 0 {
                                {crate::i18n::text("{0} · {1} tokens a day for this guild", &[a.model.clone(), a.guild_daily_tokens.to_string()])}
                            } else {
                                "{a.model}"
                            }
                        }
                    }
                    if installed.contains(&a.pubkey) {
                        span { class: "text-[10px] text-[var(--text-dim)]", {crate::i18n::text("Installed", &[])} }
                    } else {
                        button {
                            class: BUTTON,
                            onclick: {
                                let (gateway, key) = (gateway.clone(), a.pubkey.clone());
                                move |_| {
                                    gateway.send(ClientMessage::FetchAppManifest { bot_pubkey: key.clone() });
                                    looked_up.set(Some(key.clone()));
                                }
                            },
                            {crate::i18n::text("Add here", &[])}
                        }
                    }
                }
            }
            if let Some((bot_pubkey, manifest, event)) = consent() {
                if !installed.contains(&bot_pubkey) {
                    super::integrations::AppConsent {
                        guild_id,
                        bot_pubkey,
                        manifest,
                        event,
                        on_done: move |_| looked_up.set(None),
                    }
                }
            }
        }
    }
}

/// In an installed app's row: the channels it may read and who may use it (#456).
#[component]
pub fn AppAccessRow(guild_id: Id, bot: crate::protocol::BotInstall) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut open = use_signal(|| false);
    let mut channels = use_signal(|| bot.access.channels.clone());
    let mut roles = use_signal(|| bot.access.roles.clone());
    let (text_channels, guild_roles) = {
        let s = state.read();
        let chans: Vec<(Id, String)> = s
            .channels
            .iter()
            .filter(|c| c.guild_id == guild_id && c.kind == crate::protocol::ChannelKind::Text)
            .map(|c| (c.id, c.name.clone()))
            .collect();
        let roles: Vec<(Id, String)> = s
            .roles
            .get(&guild_id)
            .map(|r| r.iter().map(|r| (r.id, r.name.clone())).collect())
            .unwrap_or_default();
        (chans, roles)
    };
    let summary = match (&bot.access.channels, &bot.access.roles) {
        (None, None) => crate::i18n::text("Every channel it can see, anyone may use it", &[]),
        (Some(c), None) => {
            crate::i18n::text("{0} channels, anyone may use it", &[c.len().to_string()])
        }
        (None, Some(r)) => crate::i18n::text(
            "Every channel it can see, {0} roles may use it",
            &[r.len().to_string()],
        ),
        (Some(c), Some(r)) => crate::i18n::text(
            "{0} channels, {1} roles may use it",
            &[c.len().to_string(), r.len().to_string()],
        ),
    };
    let save = {
        let (gateway, bot_pubkey) = (gateway.clone(), bot.bot_pubkey.clone());
        move |_| {
            gateway.send(ClientMessage::SetAppAccess {
                guild_id,
                bot_pubkey: bot_pubkey.clone(),
                access: crate::protocol::AppAccess {
                    channels: channels.peek().clone(),
                    roles: roles.peek().clone(),
                },
            });
            open.set(false);
        }
    };
    rsx! {
        div { class: "space-y-1.5",
            div { class: "flex items-center gap-2",
                div { class: "flex-1 min-w-0 text-[10px] text-[var(--text-dim)] truncate", "{summary}" }
                button {
                    class: "text-[10px] text-[var(--accent-strong)] hover:underline shrink-0",
                    onclick: move |_| {
                        let now = open();
                        open.set(!now)
                    },
                    {crate::i18n::text("Access", &[])}
                }
            }
            if open() {
                div { class: "rounded border border-[var(--border)] p-2 space-y-2",
                    label { class: "flex items-center gap-2 text-xs text-[var(--text)]",
                        input {
                            r#type: "checkbox",
                            checked: channels.read().is_none(),
                            onchange: move |e| channels.set(if e.checked() { None } else { Some(Vec::new()) }),
                        }
                        {crate::i18n::text("Every channel it can see", &[])}
                    }
                    if channels.read().is_some() {
                        for (id, name) in text_channels.iter().cloned() {
                            label { key: "c-{id}", class: "flex items-center gap-2 pl-5 text-xs text-[var(--text)]",
                                input {
                                    r#type: "checkbox",
                                    checked: channels.read().as_ref().is_some_and(|c| c.contains(&id)),
                                    onchange: move |e| {
                                        if let Some(list) = channels.write().as_mut() {
                                            list.retain(|x| *x != id);
                                            if e.checked() {
                                                list.push(id);
                                            }
                                        }
                                    },
                                }
                                "#{name}"
                            }
                        }
                    }
                    label { class: "flex items-center gap-2 text-xs text-[var(--text)]",
                        input {
                            r#type: "checkbox",
                            checked: roles.read().is_none(),
                            onchange: move |e| roles.set(if e.checked() { None } else { Some(Vec::new()) }),
                        }
                        {crate::i18n::text("Anyone may use it", &[])}
                    }
                    if roles.read().is_some() {
                        for (id, name) in guild_roles.iter().cloned() {
                            label { key: "r-{id}", class: "flex items-center gap-2 pl-5 text-xs text-[var(--text)]",
                                input {
                                    r#type: "checkbox",
                                    checked: roles.read().as_ref().is_some_and(|r| r.contains(&id)),
                                    onchange: move |e| {
                                        if let Some(list) = roles.write().as_mut() {
                                            list.retain(|x| *x != id);
                                            if e.checked() {
                                                list.push(id);
                                            }
                                        }
                                    },
                                }
                                "{name}"
                            }
                        }
                        div { class: "pl-5 text-[10px] text-[var(--text-dim)]",
                            {crate::i18n::text("People who manage the guild always may.", &[])}
                        }
                    }
                    button { class: "dxf-cta", onclick: save, {crate::i18n::text("Save", &[])} }
                }
            }
        }
    }
}

/// In a channel's header: which AI agents read it, so nobody is surprised.
#[component]
pub fn AgentNotice() -> Element {
    let state = use_app_state();
    let readers: Vec<(String, String)> = {
        let s = state.read();
        let (Some(guild), Some(channel)) = (s.selected_guild, s.selected_channel) else {
            return rsx! {};
        };
        s.members
            .iter()
            .filter(|m| m.guild_id == guild)
            .filter(|m| m.reads.as_ref().is_none_or(|r| r.contains(&channel)))
            .filter_map(|m| {
                m.agent.as_ref().map(|a| {
                    (
                        m.user.username.clone(),
                        format!("{} ({})", a.provider, a.model),
                    )
                })
            })
            .collect()
    };
    if readers.is_empty() {
        return rsx! {};
    }
    let names = readers
        .iter()
        .map(|(n, _)| n.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let detail = readers
        .iter()
        .map(|(n, to)| {
            crate::i18n::text("{0} sends what it reads to {1}", &[n.clone(), to.clone()])
        })
        .collect::<Vec<_>>()
        .join("\n");
    rsx! {
        span {
            class: "shrink-0 whitespace-nowrap text-[10px] px-1.5 py-0.5 rounded border border-[var(--warn)]/40 text-[var(--warn)]",
            title: "{detail}",
            {crate::i18n::text("AI reads here: {0}", &[names])}
        }
    }
}
