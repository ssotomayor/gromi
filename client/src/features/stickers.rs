//! Stickers: the picker over the composer, and New sticker, which it opens. The dialog
//! mounts at the workspace root and hands the picker back what it made.

use dioxus::html::HasFileData;
use dioxus::prelude::*;

use super::form_kit::{DialogHead, KitStyle, SaveBar, icon, key, key_line};
use super::image_editor::{CropShape, ImageEditor};
use crate::chat_image::data_url_len;
use crate::protocol::{ClientMessage, GuildEmoji, Id, Permission};
use crate::state::{use_app_state, use_gateway};

const DIALOG: &str = "dxf-stk-dialog";
const NAME_INPUT: &str = "dxf-stk-name";
const DROP: &str = "dxf-stk-drop";
const CROP: &str = "dxf-stk-crop";
const NAME_MAX: usize = 32;
/// How long to wait for the new sticker before saying nothing came back.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Clone, Copy)]
pub struct StickerMaker {
    /// The guild a sticker is being made for, and the channel whose picker asked.
    target: Signal<Option<(Id, Id)>>,
    /// Back to that channel's picker, with the name of the sticker made, if one was.
    done: Signal<Option<(Id, Option<String>)>>,
}

pub fn use_sticker_maker() {
    let target = use_signal(|| None);
    let done = use_signal(|| None);
    use_context_provider(|| StickerMaker { target, done });
}

#[component]
pub(super) fn StickerPicker(
    channel_id: Id,
    guild_id: Id,
    mut open: Signal<bool>,
    on_open: EventHandler<()>,
) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let maker = try_use_context::<StickerMaker>();
    let mut fetched = use_signal(|| None);
    let mut landing = use_signal(|| None::<String>);
    let readies = use_memo(move || state.read().readies);
    use_effect(move || {
        if open() {
            let session = (guild_id, readies());
            if *fetched.peek() != Some(session)
                || !state.peek().guild_stickers.contains_key(&guild_id)
            {
                gateway.send(ClientMessage::FetchGuildStickers { guild_id });
                fetched.set(Some(session));
            }
        }
    });
    use_effect(move || {
        let Some(StickerMaker { mut done, .. }) = maker else {
            return;
        };
        let Some((channel, made)) = done() else {
            return;
        };
        done.set(None);
        if channel == channel_id {
            landing.set(made);
            open.set(true);
            on_open.call(());
        }
    });
    let dismiss = super::dismiss::use_dismiss(open);
    rsx! {
        div { style: "display: contents;", "data-dismiss": "{dismiss}",
            super::chat_tools::ToolButton {
                icon: super::icons::STICKER,
                title: crate::i18n::text("Stickers", &[]),
                active: open(),
                tip_side: "top",
                on_click: move |_| {
                    open.toggle();
                    if open() { on_open.call(()); }
                },
            }
        }
        if open() {
            StickerPanel { channel_id, guild_id, open, landing, dismiss: dismiss.clone() }
        }
    }
}

fn eval_grid(grid: &str, key: &str) {
    let _ = document::eval(&format!(
        "({})({grid:?}, {key:?});",
        include_str!("../../assets/sticker-grid.js")
    ));
}

/// Where the focus goes when the tile that held it is about to disappear.
fn focus_search(grid: &str) {
    let _ = document::eval(&format!(
        "document.getElementById({grid:?})?.closest('[role=\"dialog\"]')?.querySelector('input')?.focus();"
    ));
}

fn focus_tile(grid: &str, name: &str) {
    let selector = serde_json::to_string(&format!("[data-sticker=\"{name}\"]")).unwrap_or_default();
    let _ = document::eval(&format!(
        "requestAnimationFrame(()=>document.getElementById({grid:?})?.querySelector({selector})?.focus());"
    ));
}

#[component]
fn StickerPanel(
    channel_id: Id,
    guild_id: Id,
    mut open: Signal<bool>,
    mut landing: Signal<Option<String>>,
    dismiss: String,
) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let maker = try_use_context::<StickerMaker>();
    let grid = use_hook(|| format!("dxf-stk-grid-{}", uuid::Uuid::new_v4().simple()));
    let mut query = use_signal(String::new);
    let mut at = use_signal(|| 0_usize);
    let mut menu = use_signal(|| None::<Id>);
    let mut menu_open = use_signal(|| false);
    let mut deleting = use_signal(|| None::<(Id, String)>);
    let menu_dismiss = super::dismiss::use_dismiss(menu_open);
    // Taken once: the grid mounts again whenever a search that found nothing is cleared.
    let mut land = use_signal(|| landing.peek().clone());
    use_effect(move || {
        if landing.peek().is_some() {
            landing.set(None);
        }
    });

    let manage = state.read().can(guild_id, Permission::ManageEmojis);
    let guild_name = state
        .read()
        .guilds
        .iter()
        .find(|g| g.id == guild_id)
        .map(|g| g.name.clone())
        .unwrap_or_default();
    let held = state.read().guild_stickers.get(&guild_id).cloned();
    let empty = held.as_ref().is_some_and(Vec::is_empty);
    let shown = held.as_ref().map(|all| matching(all, &query()));
    let current = at().min(shown.as_ref().map_or(0, |s| s.len().saturating_sub(1)));

    let close = {
        let dismiss = dismiss.clone();
        move || {
            open.set(false);
            let _ = document::eval(&format!(
                "document.querySelector('[data-dismiss=\"{dismiss}\"] button')?.focus();"
            ));
        }
    };
    let make = maker
        .filter(|_| manage)
        .map(|StickerMaker { mut target, .. }| {
            EventHandler::new(move |_: MouseEvent| {
                open.set(false);
                target.set(Some((guild_id, channel_id)));
            })
        });
    let mut open_menu = move |id: Id| {
        menu.set(Some(id));
        menu_open.set(true);
    };

    rsx! {
        div {
            "data-dismiss": "{dismiss}",
            class: if empty { "dxf-stk-panel dxf-stk-panel-empty dxf-pop-in" } else { "dxf-stk-panel dxf-pop-in" },
            "data-asking": "{deleting().is_some()}",
            role: "dialog",
            aria_label: crate::i18n::text("Stickers", &[]),
            onkeydown: {
                let mut close = close.clone();
                move |e: KeyboardEvent| {
                    if e.key() == Key::Escape {
                        e.prevent_default();
                        e.stop_propagation();
                        close();
                    }
                }
            },
            KitStyle {}
            div { class: "dxf-stk-head",
                span { class: "dxf-kit-display dxf-stk-title", {crate::i18n::text("Stickers", &[])} }
                span { class: "dxf-stk-guild", title: "{guild_name}", "{guild_name}" }
                if let Some(make) = make.filter(|_| !empty) {
                    button { r#type: "button", class: "dxf-btn-quiet", onclick: move |e| make.call(e),
                        {icon(super::icons::PLUS)}
                        {crate::i18n::text("New sticker", &[])}
                    }
                }
                button {
                    r#type: "button",
                    class: "dxf-kit-icon-btn dxf-stk-close",
                    aria_label: crate::i18n::text("Close stickers", &[]),
                    title: crate::i18n::text("Close", &[]),
                    onclick: { let mut close = close.clone(); move |_| close() },
                    {icon(super::icons::CLOSE)}
                }
            }
            if empty {
                div { class: "dxf-stk-none",
                    onmounted: move |e: MountedEvent| {
                        let panel = e.data();
                        async move { let _ = panel.set_focus(true).await; }
                    },
                    tabindex: "-1",
                    span { class: "dxf-stk-none-pic dxf-stk-checks", crate::app::GromiMark { kind: crate::app::Mark::Full, class: "dxf-stk-none-mark" } }
                    strong { class: "dxf-kit-display dxf-stk-none-title", {crate::i18n::text("No stickers here yet", &[])} }
                    p { class: "dxf-kit-help", {crate::i18n::text("Stickers are pictures sent on their own, bigger than emoji. Every guild has its own.", &[])} }
                    if let Some(make) = make {
                        button { r#type: "button", class: "dxf-cta dxf-btn-lg", onclick: move |e| make.call(e),
                            {icon(super::icons::PLUS)}
                            {crate::i18n::text("Add the first sticker", &[])}
                        }
                    } else if !manage {
                        p { class: "dxf-kit-help", {crate::i18n::text("Someone who can manage emoji and stickers can add them.", &[])} }
                    }
                }
            } else {
                label { class: "dxf-stk-search",
                    {icon(super::icons::SEARCH)}
                    input {
                        r#type: "text",
                        placeholder: crate::i18n::text("Find a sticker", &[]),
                        aria_label: crate::i18n::text("Find a sticker", &[]),
                        aria_controls: "{grid}",
                        value: "{query}",
                        onmounted: {
                            move |e: MountedEvent| {
                                let field = e.data();
                                let search_first = land.peek().is_none();
                                async move {
                                    if search_first { let _ = field.set_focus(true).await; }
                                }
                            }
                        },
                        oninput: move |e| { query.set(e.value()); at.set(0); },
                        onkeydown: {
                            let grid = grid.clone();
                            move |e: KeyboardEvent| match e.key() {
                                // The composer's form is an ancestor: Enter here would send the draft.
                                Key::Enter => e.prevent_default(),
                                Key::ArrowDown => {
                                    e.prevent_default();
                                    eval_grid(&grid, "ArrowDown");
                                }
                                _ => {}
                            }
                        },
                    }
                }
                div { class: "dxf-stk-scroll",
                    match shown {
                        None => rsx! { p { class: "dxf-stk-note", role: "status", {crate::i18n::text("Loading…", &[])} } },
                        Some(list) if list.is_empty() => rsx! {
                            p { class: "dxf-stk-note", role: "status", {crate::i18n::text("No sticker is called that.", &[])} }
                        },
                        Some(list) => rsx! {
                            div {
                                id: "{grid}",
                                class: "dxf-stk-grid",
                                role: "listbox",
                                aria_label: crate::i18n::text("Stickers", &[]),
                                onmounted: {
                                    let grid = grid.clone();
                                    move |_| {
                                        let made = land.write().take();
                                        if let Some(name) = made { focus_tile(&grid, &name) }
                                    }
                                },
                                onkeydown: {
                                    let grid = grid.clone();
                                    move |e: KeyboardEvent| {
                                        let key = match e.key() {
                                            Key::ArrowLeft => "ArrowLeft",
                                            Key::ArrowRight => "ArrowRight",
                                            Key::ArrowUp => "ArrowUp",
                                            Key::ArrowDown => "ArrowDown",
                                            Key::Home => "Home",
                                            Key::End => "End",
                                            _ => return,
                                        };
                                        e.prevent_default();
                                        eval_grid(&grid, key);
                                    }
                                },
                                for (i, sticker) in list.into_iter().enumerate() {
                                    StickerTile {
                                        key: "{sticker.id}",
                                        src: state.read().media_src(&sticker.image).map(str::to_owned),
                                        name: sticker.shortcode.clone(),
                                        current: i == current,
                                        manage,
                                        menu_open: menu_open() && menu() == Some(sticker.id),
                                        menu_dismiss: menu_dismiss.clone(),
                                        on_focus: move |_| at.set(i),
                                        on_send: {
                                            let gateway = gateway.clone();
                                            let sticker_id = sticker.id;
                                            move |_| {
                                                gateway.send(ClientMessage::SendSticker { channel_id, sticker_id });
                                                open.set(false);
                                                state.write().request_composer_focus(channel_id);
                                            }
                                        },
                                        on_menu: {
                                            let id = sticker.id;
                                            let (grid, name) = (grid.clone(), sticker.shortcode.clone());
                                            move |show: bool| if show { open_menu(id) } else {
                                                menu_open.set(false);
                                                focus_tile(&grid, &name);
                                            }
                                        },
                                        on_delete: {
                                            let (id, name) = (sticker.id, sticker.shortcode.clone());
                                            move |_| {
                                                menu_open.set(false);
                                                deleting.set(Some((id, name.clone())));
                                            }
                                        },
                                    }
                                }
                            }
                        },
                    }
                }
                div { class: "dxf-stk-foot dxf-keys",
                    {key_line(&crate::i18n::text("{0} or {1} sends it", &[key(crate::i18n::label("Click")), key("Enter")]))}
                    {key_line(&crate::i18n::text("{0} move", &[key(crate::i18n::label("Arrows"))]))}
                    {key_line(&crate::i18n::text("{0} closes", &[key("Esc")]))}
                }
            }
            if let Some((sticker_id, name)) = deleting() {
                super::form_kit::ConfirmPrompt {
                    title: crate::i18n::text("Delete :{0}:?", std::slice::from_ref(&name)),
                    help: crate::i18n::text("Nobody will be able to send it any more. Messages that used it keep the picture.", &[]),
                    keep_label: crate::i18n::text("Cancel", &[]),
                    confirm_label: crate::i18n::text("Delete", &[]),
                    on_keep: {
                        let grid = grid.clone();
                        move |_| {
                            deleting.set(None);
                            focus_tile(&grid, &name);
                        }
                    },
                    on_confirm: {
                        let gateway = gateway.clone();
                        let grid = grid.clone();
                        move |_| {
                            deleting.set(None);
                            gateway.send(ClientMessage::DeleteGuildSticker { guild_id, sticker_id });
                            focus_search(&grid);
                        }
                    },
                }
            }
        }
    }
}

/// The stickers whose name holds what was typed, colons and case aside.
fn matching(all: &[GuildEmoji], query: &str) -> Vec<GuildEmoji> {
    all.iter()
        .filter(|s| super::chat::emoji_matches(query, &s.shortcode))
        .cloned()
        .collect()
}

#[component]
fn StickerTile(
    src: Option<String>,
    name: String,
    current: bool,
    manage: bool,
    menu_open: bool,
    menu_dismiss: String,
    on_focus: EventHandler<()>,
    on_send: EventHandler<()>,
    /// Opens the ⋯ menu, or closes it and gives the tile its focus back.
    on_menu: EventHandler<bool>,
    on_delete: EventHandler<()>,
) -> Element {
    let menu_id = use_hook(|| format!("dxf-stk-menu-{}", uuid::Uuid::new_v4().simple()));
    let stop = if current { "0" } else { "-1" };
    rsx! {
        div {
            class: if menu_open { "dxf-stk-cell dxf-stk-cell-open" } else { "dxf-stk-cell" },
            role: "presentation",
            oncontextmenu: move |e| {
                if manage {
                    e.prevent_default();
                    on_menu.call(true);
                }
            },
            onkeydown: move |e: KeyboardEvent| {
                let asked = e.key() == Key::ContextMenu || (e.key() == Key::F10 && e.modifiers().shift());
                if manage && asked {
                    e.prevent_default();
                    on_menu.call(true);
                }
            },
            button {
                r#type: "button",
                class: "dxf-stk-tile",
                role: "option",
                aria_selected: "{current}",
                aria_label: crate::i18n::text("Send sticker {0}", std::slice::from_ref(&name)),
                title: ":{name}:",
                tabindex: stop,
                "data-sticker": "{name}",
                onfocus: move |_| on_focus.call(()),
                onclick: move |_| on_send.call(()),
                span { class: "dxf-stk-pic",
                    if let Some(src) = src { img { src, alt: "", draggable: false } }
                }
                span { class: "dxf-stk-name", "{name}" }
            }
            if manage {
                span { class: "dxf-stk-tools",
                    button {
                        r#type: "button",
                        class: "dxf-stk-more",
                        aria_label: crate::i18n::text("More for {0}", std::slice::from_ref(&name)),
                        aria_haspopup: "menu",
                        aria_expanded: "{menu_open}",
                        tabindex: stop,
                        "data-dismiss": "{menu_dismiss}",
                        onclick: move |_| on_menu.call(!menu_open),
                        {icon(super::icons::MORE_HORIZONTAL)}
                    }
                    // The top layer: the grid scrolls, and the picker sits in a grid panel (trap 22).
                    if menu_open {
                        div {
                            id: "{menu_id}",
                            "popover": "manual",
                            "data-dismiss": "{menu_dismiss}",
                            class: "dxf-stk-menu",
                            role: "menu",
                            aria_label: crate::i18n::text("More for {0}", std::slice::from_ref(&name)),
                            onmounted: {
                                let id = menu_id.clone();
                                move |_| {
                                    let _ = document::eval(&format!("({})({id:?});", include_str!("../../assets/anchored-popover.js")));
                                    super::focus::focus_first(&id);
                                }
                            },
                            onkeydown: {
                                let id = menu_id.clone();
                                move |e: KeyboardEvent| {
                                    e.stop_propagation();
                                    if super::focus::menu_keys(&e, &id) { on_menu.call(false); }
                                }
                            },
                            button {
                                r#type: "button",
                                class: "dxf-menu-item",
                                role: "menuitem",
                                onclick: {
                                    let code = format!(":{name}:");
                                    move |_| {
                                        crate::clipboard::copy_text(&code);
                                        on_menu.call(false);
                                    }
                                },
                                {icon(super::icons::COPY)}
                                {crate::i18n::text("Copy name", &[])}
                            }
                            button {
                                r#type: "button",
                                class: "dxf-menu-item dxf-danger",
                                role: "menuitem",
                                onclick: move |_| on_delete.call(()),
                                {icon(super::icons::TRASH)}
                                {crate::i18n::text("Delete sticker", &[])}
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn NewStickerDialog() -> Element {
    let state = use_app_state();
    let Some(StickerMaker {
        mut target,
        mut done,
    }) = try_use_context::<StickerMaker>()
    else {
        return rsx! {};
    };
    let Some((guild_id, channel_id)) =
        target().filter(|(guild, _)| state.read().can(*guild, Permission::ManageEmojis))
    else {
        return rsx! {};
    };
    rsx! {
        NewSticker {
            key: "{guild_id}",
            guild_id,
            on_close: move |made: Option<String>| {
                target.set(None);
                done.set(Some((channel_id, made)));
            },
        }
    }
}

#[derive(Clone, PartialEq)]
struct Waiting {
    name: String,
    attempt: u32,
    /// A sticker of this name was there already, so finding one is not our answer.
    taken: bool,
    toast: Option<String>,
}

#[component]
fn NewSticker(guild_id: Id, on_close: EventHandler<Option<String>>) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let mut name = use_signal(String::new);
    let mut picture = use_signal(|| None::<String>);
    // What the crop starts from, so Crop can open it again.
    let mut source = use_signal(|| None::<String>);
    let mut cropping = use_signal(|| None::<String>);
    let mut over = use_signal(|| false);
    let mut unreadable = use_signal(|| None::<String>);
    let mut refused = use_signal(|| None::<String>);
    let mut waiting = use_signal(|| None::<Waiting>);
    let mut attempts = use_signal(|| 0_u32);

    use_effect(move || {
        let Some(w) = waiting() else { return };
        let s = state.read();
        let made = !w.taken
            && s.guild_stickers
                .get(&guild_id)
                .is_some_and(|all| all.iter().any(|x| x.shortcode == w.name));
        let error = s
            .error_toast
            .clone()
            .filter(|t| Some(t) != w.toast.as_ref());
        drop(s);
        if made {
            waiting.set(None);
            on_close.call(Some(w.name));
        } else if let Some(message) = error {
            state.write().error_toast = None;
            waiting.set(None);
            refused.set(Some(message));
        }
    });

    let mut take = move |read: Result<String, String>| match read {
        Ok(image) => {
            unreadable.set(None);
            cropping.set(Some(image));
        }
        Err(message) => unreadable.set(Some(message)),
    };
    let choose = move |_| {
        spawn(async move {
            let filter = [(
                crate::i18n::label("Image"),
                crate::file_dialog::STORED_IMAGE_EXTENSIONS,
            )];
            match crate::file_dialog::pick_file(&filter).await {
                Ok(Some(path)) => {
                    let limit = CropShape::Sticker.input_limit();
                    let read = gromi_rt::task::spawn_blocking(move || {
                        crate::chat_image::attach_file(&path, limit)
                    });
                    take(read.await.unwrap_or_else(|e| Err(e.to_string())));
                }
                Ok(None) => {}
                Err(message) => take(Err(message)),
            }
        });
    };
    let drop_picture = move |e: DragEvent| {
        e.prevent_default();
        over.set(false);
        if waiting.peek().is_some() {
            return;
        }
        let Some(file) = e.files().into_iter().next() else {
            return;
        };
        let Some(bytes) = crate::chat_image::read_dropped(&file.path()) else {
            take(Err("Couldn't read that file.".into()));
            return;
        };
        spawn(async move {
            let limit = CropShape::Sticker.input_limit();
            let read = gromi_rt::task::spawn_blocking(move || {
                crate::chat_image::attach_dropped(&bytes, limit)
            });
            take(read.await.unwrap_or_else(|e| Err(e.to_string())));
        });
    };
    let mut cropped = move |image: String| {
        if let Some(from) = cropping.write().take() {
            source.set(Some(from));
        }
        picture.set(Some(image));
        refused.set(None);
        focus(NAME_INPUT);
    };

    let limit = state.read().file_policy().max_sticker_bytes as usize;
    let size = use_memo(move || picture.read().as_deref().and_then(dimensions));
    let weight = picture.read().as_deref().map(|url| Weight::of(url, limit));
    let too_big = weight.is_some_and(|w| w.over);
    let busy = waiting().is_some();
    let ready = weight.is_some() && !too_big && !busy && !name().trim().is_empty();
    let add = use_callback(move |()| {
        let Some(image) = picture.peek().clone() else {
            return;
        };
        let stored = name.peek().trim().to_ascii_lowercase();
        let attempt = *attempts.peek() + 1;
        attempts.set(attempt);
        refused.set(None);
        {
            let s = state.peek();
            waiting.set(Some(Waiting {
                taken: s
                    .guild_stickers
                    .get(&guild_id)
                    .is_some_and(|all| all.iter().any(|x| x.shortcode == stored)),
                name: stored,
                attempt,
                toast: s.error_toast.clone(),
            }));
        }
        gateway.send(ClientMessage::CreateGuildSticker {
            guild_id,
            name: name.peek().clone(),
            image,
        });
        spawn(async move {
            gromi_rt::time::sleep(PATIENCE).await;
            if waiting
                .peek()
                .as_ref()
                .is_some_and(|w| w.attempt == attempt)
            {
                waiting.set(None);
                refused.set(Some("No answer from the server. Try again.".into()));
            }
        });
    });

    let (guild_name, me, my_name, tint) = {
        let s = state.read();
        let me = s
            .self_user
            .as_ref()
            .map(|u| u.pubkey.clone())
            .unwrap_or_default();
        let guild_name = s
            .guilds
            .iter()
            .find(|g| g.id == guild_id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let my_name = s.display_name(&me);
        let tint = crate::chat_view::name_color(&s, Some(guild_id), &me);
        (guild_name, me, my_name, tint)
    };
    let clock = use_hook(|| chrono::Local::now().format("%H:%M").to_string());
    let letters = name().chars().count();

    rsx! {
        // The top layer, like the crop it opens: a chat drawn inside a grid panel would trap both (trap 22).
        div {
            "popover": "manual",
            class: "dxf-top-layer",
            onmounted: move |_| {
                let _ = document::eval(&format!(
                    "const d=document.getElementById({DIALOG:?});d?.closest('[popover]')?.showPopover?.();document.getElementById({DROP:?})?.focus();"
                ));
            },
            KitStyle {}
            div {
                class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
                onclick: move |_| on_close.call(None),
                div {
                    id: DIALOG,
                    class: "dxf-modal-in dxf-kit-dialog dxf-stk-dialog",
                    role: "dialog",
                    aria_modal: "true",
                    aria_labelledby: "dxf-stk-dialog-title",
                    onclick: move |e| e.stop_propagation(),
                    onkeydown: move |e| {
                        if super::focus::trap(&e, DIALOG) {
                            on_close.call(None);
                        }
                    },
                    DialogHead {
                        title_id: "dxf-stk-dialog-title",
                        title: crate::i18n::text("New sticker", &[]),
                        sub: crate::i18n::text("for {0}", &[guild_name]),
                        picture: rsx! {},
                        on_close: move |_| on_close.call(None),
                    }
                    div {
                        class: "dxf-stk-body",
                        ondragover: move |e: DragEvent| { e.prevent_default(); over.set(true); },
                        ondragleave: move |_| over.set(false),
                        ondrop: drop_picture,
                        div {
                            class: "dxf-stk-left",
                            if let (Some(src), Some(weight)) = (picture(), weight) {
                                div {
                                    class: "dxf-stk-frame dxf-stk-checks",
                                    "data-over": "{over}",
                                    "data-full": "{too_big}",
                                    img { src, alt: crate::i18n::text("Your sticker", &[]), draggable: false }
                                }
                                div { class: "dxf-stk-row",
                                    button { r#type: "button", class: "dxf-btn-quiet", disabled: busy, onclick: move |_| cropping.set(source()),
                                        {icon(super::icons::CROP)}
                                        {crate::i18n::text("Crop", &[])}
                                    }
                                    button { r#type: "button", class: "dxf-btn-quiet", disabled: busy, onclick: choose,
                                        {icon(super::icons::IMAGE)}
                                        {crate::i18n::text("Change", &[])}
                                    }
                                }
                                div { class: "dxf-stk-weight", "data-full": "{too_big}",
                                    div { class: "dxf-stk-weight-line",
                                        span { if let Some((w, h)) = size() { "{w} × {h}" } }
                                        span { class: "dxf-kit-mono dxf-stk-weight-kb",
                                            {crate::i18n::text("{0} KB / {1} KB", &[weight.used_kb.to_string(), weight.limit_kb.to_string()])}
                                        }
                                    }
                                    span {
                                        class: "dxf-stk-track",
                                        role: "meter",
                                        aria_label: crate::i18n::text("Size", &[]),
                                        aria_valuemin: "0",
                                        aria_valuemax: "{weight.limit_kb}",
                                        aria_valuenow: "{weight.used_kb.min(weight.limit_kb)}",
                                        span { class: "dxf-stk-fill", style: "width: {weight.percent}%;" }
                                    }
                                }
                            } else {
                                button {
                                    id: DROP,
                                    r#type: "button",
                                    class: "dxf-stk-drop",
                                    "data-over": "{over}",
                                    aria_describedby: "dxf-stk-drop-help",
                                    onclick: choose,
                                    span { class: "dxf-stk-drop-icon", {icon(super::icons::IMAGE_PLUS)} }
                                    strong { {crate::i18n::text("Drop a picture here", &[])} }
                                    span { class: "dxf-stk-drop-or", {crate::i18n::text("or choose one", &[])} }
                                }
                                p { id: "dxf-stk-drop-help", class: "dxf-kit-help dxf-stk-center", {crate::i18n::text("PNG, JPEG, GIF or WebP. You'll crop it to a square next.", &[])} }
                            }
                            if let Some(message) = unreadable() {
                                p { class: "dxf-kit-help dxf-kit-error", role: "alert", {crate::i18n::message(&message)} }
                            }
                        }
                        div { class: "dxf-stk-right",
                            div { class: "dxf-kit-field",
                                div { class: "dxf-stk-label-line",
                                    label { class: "dxf-kit-label", r#for: NAME_INPUT, {crate::i18n::text("Name", &[])} }
                                    span { class: "dxf-kit-mono dxf-stk-count", "{letters}/{NAME_MAX}" }
                                }
                                input {
                                    id: NAME_INPUT,
                                    class: "dxf-input",
                                    r#type: "text",
                                    maxlength: NAME_MAX as i64,
                                    placeholder: crate::i18n::text("e.g. gromi_hola", &[]),
                                    value: "{name}",
                                    aria_invalid: "{refused().is_some()}",
                                    aria_describedby: "dxf-stk-name-help",
                                    oninput: move |e| { name.set(e.value()); refused.set(None); },
                                    onkeydown: move |e: KeyboardEvent| {
                                        if e.key() == Key::Enter {
                                            e.prevent_default();
                                            if ready { add.call(()); }
                                        }
                                    },
                                }
                                if let Some(message) = refused() {
                                    p { id: "dxf-stk-name-help", class: "dxf-kit-help dxf-kit-error", role: "alert", {crate::i18n::message(&message)} }
                                } else {
                                    p { id: "dxf-stk-name-help", class: "dxf-kit-help", {crate::i18n::text("Shown when someone hovers it, and used to find it in search.", &[])} }
                                }
                            }
                            if let Some(weight) = weight.filter(|w| w.over) {
                                div { class: "dxf-stk-alert", role: "alert",
                                    {icon(super::icons::ALERT)}
                                    p {
                                        strong { {crate::i18n::text("Too big for this server ({0} KB of {1} KB).", &[weight.used_kb.to_string(), weight.limit_kb.to_string()])} }
                                        " "
                                        {crate::i18n::text("Crop in closer, or choose a smaller picture.", &[])}
                                    }
                                }
                            }
                            div { class: "dxf-kit-field",
                                span { class: "dxf-kit-overline", {crate::i18n::text("In chat", &[])} }
                                div { class: "dxf-stk-chat",
                                    super::profiles::Avatar { pubkey: me, name: my_name.clone(), size: "w-9 h-9" }
                                    div { class: "dxf-stk-chat-text",
                                        span { class: "dxf-stk-chat-who",
                                            strong { style: "color: {tint};", "{my_name}" }
                                            time { "{clock}" }
                                        }
                                        if let Some(src) = picture() {
                                            img { src, alt: "", draggable: false }
                                        } else {
                                            span { class: "dxf-stk-chat-none" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    SaveBar {
                        hint: crate::i18n::text("Everyone in this guild can send it.", &[]),
                        error: None,
                        save_label: if busy { crate::i18n::text("Adding…", &[]) } else { crate::i18n::text("Add sticker", &[]) },
                        save_icon: super::icons::PLUS,
                        save_disabled: !ready,
                        on_cancel: move |_| on_close.call(None),
                        on_save: move |_| add.call(()),
                    }
                }
            }
            if let Some(src) = cropping() {
                div {
                    id: CROP,
                    tabindex: "-1",
                    class: "dxf-stk-crop",
                    onmounted: move |_| focus(CROP),
                    onkeydown: move |e| {
                        if super::focus::trap(&e, CROP) {
                            cropping.set(None);
                            super::focus::focus_first(DIALOG);
                        }
                    },
                    ImageEditor {
                        src: src.clone(),
                        shape: CropShape::Sticker,
                        on_cancel: move |_| {
                            cropping.set(None);
                            super::focus::focus_first(DIALOG);
                        },
                        on_original: (data_url_len(&src) <= limit).then(|| {
                            let src = src.clone();
                            EventHandler::new(move |_| cropped(src.clone()))
                        }),
                        on_apply: move |image: String| cropped(image),
                    }
                }
            }
        }
    }
}

fn focus(id: &str) {
    let _ = document::eval(&format!(
        "requestAnimationFrame(()=>document.getElementById({id:?})?.focus());"
    ));
}

/// A sticker's bytes against the server's limit, in the KB the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Weight {
    used_kb: usize,
    limit_kb: usize,
    percent: usize,
    over: bool,
}

impl Weight {
    fn of(url: &str, limit: usize) -> Self {
        Self::new(data_url_len(url), limit)
    }

    /// The size rounds up and the limit down, so a sticker one byte over never reads as fitting.
    fn new(used: usize, limit: usize) -> Self {
        Self {
            used_kb: used.div_ceil(1000),
            limit_kb: limit / 1000,
            percent: (used * 100).checked_div(limit).map_or(100, |p| p.min(100)),
            over: used > limit,
        }
    }
}

fn dimensions(url: &str) -> Option<(u32, u32)> {
    let bytes = crate::chat_image::data_url_bytes(url).ok()?;
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppState, GatewayTx};

    fn sticker(name: &str) -> GuildEmoji {
        GuildEmoji {
            id: Id::new_v4(),
            guild_id: Id::new_v4(),
            shortcode: name.into(),
            image: format!("media:{name}.png"),
            added_by: String::new(),
            created_ms: 0,
        }
    }

    #[test]
    fn the_search_reads_a_name_with_or_without_its_colons() {
        let all = [sticker("gromi_hola"), sticker("leche"), sticker("gromi_dj")];
        let names = |q: &str| -> Vec<String> {
            matching(&all, q).into_iter().map(|s| s.shortcode).collect()
        };
        assert_eq!(names(""), ["gromi_hola", "leche", "gromi_dj"]);
        assert_eq!(names(" GROMI"), ["gromi_hola", "gromi_dj"]);
        assert_eq!(names(":leche:"), ["leche"]);
        assert!(names("pepe").is_empty());
    }

    #[test]
    fn a_sticker_one_byte_over_the_limit_never_reads_as_fitting() {
        let fits = Weight::new(84_000, 256_000);
        assert_eq!((fits.used_kb, fits.limit_kb, fits.over), (84, 256, false));
        assert_eq!(fits.percent, 32);
        assert!(!Weight::new(256_000, 256_000).over);
        let over = Weight::new(256_001, 256_000);
        assert_eq!((over.used_kb, over.limit_kb, over.over), (257, 256, true));
        assert_eq!(over.percent, 100);
    }

    #[test]
    fn the_size_shown_is_the_pictures_own() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(48, 32)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let url = crate::image_edit::to_data_url(bytes.get_ref(), "image/png");
        assert_eq!(dimensions(&url), Some((48, 32)));
        assert_eq!(dimensions("data:image/png;base64,AAAA"), None);
    }

    type Export = std::rc::Rc<std::cell::RefCell<Option<StickerMaker>>>;

    #[derive(Clone)]
    struct Setup {
        guild: Id,
        owner: bool,
        stickers: Option<Vec<GuildEmoji>>,
        maker: Export,
        sent: GatewayTx,
    }

    /// Every text and attribute value drawn, for asking what a person was offered.
    fn drawn(dom: &mut VirtualDom) -> Vec<String> {
        use dioxus::core::{AttributeValue, Mutation};
        let mut out = Vec::new();
        for edit in dom.rebuild_to_vec().edits {
            match edit {
                Mutation::CreateTextNode { value, .. } | Mutation::SetText { value, .. } => {
                    out.push(value);
                }
                Mutation::SetAttribute {
                    value: AttributeValue::Text(value),
                    ..
                } => out.push(value),
                _ => {}
            }
        }
        out
    }

    fn panel(owner: bool, stickers: Option<Vec<GuildEmoji>>) -> Vec<String> {
        crate::identity::test_config_dir();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let setup = Setup {
            guild: Id::new_v4(),
            owner,
            stickers,
            maker: Default::default(),
            sent: GatewayTx(tx),
        };
        let mut dom = VirtualDom::new_with_props(
            |setup: Setup| {
                let guild = setup.guild;
                let state = use_signal(|| {
                    let mut s = AppState::empty();
                    s.self_user = Some(crate::protocol::User {
                        pubkey: "me".into(),
                        username: "me".into(),
                    });
                    s.guilds.push(
                        serde_json::from_value(serde_json::json!({
                            "id": guild, "name": "Burrow", "icon": null,
                            "owner_pubkey": if setup.owner { "me" } else { "someone" },
                        }))
                        .unwrap(),
                    );
                    if let Some(all) = setup.stickers.clone() {
                        s.guild_stickers.insert(guild, all);
                    }
                    s
                });
                provide_context(state);
                provide_context(setup.sent.clone());
                use_sticker_maker();
                *setup.maker.borrow_mut() = Some(use_context::<StickerMaker>());
                let open = use_signal(|| true);
                let landing = use_signal(|| None);
                rsx! {
                    StickerPanel { channel_id: Id::nil(), guild_id: guild, open, landing, dismiss: "k" }
                }
            },
            setup,
        );
        drawn(&mut dom)
    }

    #[test]
    fn only_someone_who_manages_stickers_is_offered_to_add_or_change_them() {
        let has = |drawn: &[String], text: &str| drawn.iter().any(|d| d == text);
        let stickers = || Some(vec![sticker("gromi_hola")]);

        let managed = panel(true, stickers());
        assert!(has(&managed, "Send sticker gromi_hola"));
        assert!(has(&managed, "New sticker"));
        assert!(has(&managed, "More for gromi_hola"));

        let member = panel(false, stickers());
        assert!(has(&member, "Send sticker gromi_hola"));
        assert!(!has(&member, "New sticker"));
        assert!(!has(&member, "More for gromi_hola"));
    }

    #[test]
    fn an_empty_guild_says_who_can_add_the_first() {
        let has = |drawn: &[String], text: &str| drawn.iter().any(|d| d == text);
        let who = "Someone who can manage emoji and stickers can add them.";

        let managed = panel(true, Some(Vec::new()));
        assert!(has(&managed, "Add the first sticker"));
        assert!(!has(&managed, "New sticker") && !has(&managed, who));

        let member = panel(false, Some(Vec::new()));
        assert!(has(&member, who));
        assert!(!has(&member, "Add the first sticker"));

        let loading = panel(true, None);
        assert!(has(&loading, "Loading…") && !has(&loading, "No stickers here yet"));
    }
}
