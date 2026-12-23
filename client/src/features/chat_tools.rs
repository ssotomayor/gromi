use base64::Engine as _;
use dioxus::prelude::*;

use crate::protocol::{Attachment, Id};
use crate::state::{use_app_state, use_gateway};

pub(super) use crate::compose::read_file;

/// Search is a field in the header; Pinned messages opens from the ⋮ menu, which bumps `pins_asked`.
#[component]
pub(super) fn ChatTools(channel_id: Id, pins_asked: ReadSignal<u32>) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    let mut panel = use_signal(|| "");
    let mut text = use_signal(String::new);
    let mut author = use_signal(String::new);
    let mut after = use_signal(String::new);
    let mut before = use_signal(String::new);
    let mut files = use_signal(|| false);
    let mut pins = use_signal(|| false);
    let mut offset = use_signal(|| 0_u32);
    let mut request = use_signal(|| None::<Id>);
    let mut local_results = use_signal(|| None::<Vec<crate::protocol::Message>>);
    let mut error = use_signal(|| None::<String>);
    let is_dm = state.read().dm_of(channel_id).is_some();
    let search_gateway = gateway.clone();
    let search = move |page: u32, only_pins: bool| {
        let form = crate::message_search::Form {
            text: text(),
            author: author(),
            after: after(),
            before: before(),
            files: files(),
            pins: pins(),
        };
        let query = match crate::message_search::query(&form, only_pins) {
            Ok(query) => query,
            Err(e) => {
                error.set(Some(e));
                return;
            }
        };
        offset.set(page);
        error.set(None);
        if is_dm {
            local_results.set(Some(crate::message_search::dm_results(
                &state.peek(),
                channel_id,
                &query,
                page,
            )));
            return;
        }
        let id = uuid::Uuid::new_v4();
        request.set(Some(id));
        search_gateway.send(crate::message_search::request(channel_id, id, page, query));
        spawn(async move {
            gromi_rt::time::sleep(crate::message_search::PATIENCE).await;
            let finished = crate::message_search::results(&state.read(), channel_id, id).is_some();
            if request() == Some(id) && !finished {
                request.set(None);
                error.set(Some(crate::message_search::STALLED.into()));
            }
        });
    };
    let results = if is_dm {
        local_results()
    } else {
        request().and_then(|id| crate::message_search::results(&state.read(), channel_id, id))
    };
    let authors: Vec<_> = {
        let s = state.read();
        if let Some(dm) = s.dm_of(channel_id) {
            let peer = &dm.other_pubkey;
            let mut authors = vec![(peer.clone(), s.display_name(peer))];
            if let Some(me) = &s.identity {
                authors.push((me.pubkey.clone(), me.display_name.clone()));
            }
            authors
        } else if let Some(channel) = s.channels.iter().find(|c| c.id == channel_id) {
            s.members_of(channel.guild_id)
                .into_iter()
                .map(|m| (m.user.pubkey.clone(), m.user.username.clone()))
                .collect()
        } else {
            return rsx! {};
        }
    };
    let title = match panel() {
        "search" => "Search messages",
        "pins" => "Pinned messages",
        _ => "",
    };
    let mut seen_pins = use_signal(|| *pins_asked.peek());
    {
        let mut search = search.clone();
        use_effect(move || {
            let asked = pins_asked();
            if asked != *seen_pins.peek() {
                seen_pins.set(asked);
                panel.set("pins");
                error.set(None);
                search(0, true);
            }
        });
    }
    rsx! {
        form {
            class: "dxf-chat-search relative z-30 shrink",
            role: "search",
            onsubmit: { let mut search = search.clone(); move |e: FormEvent| {
                e.prevent_default();
                panel.set("search");
                search(0, false);
            } },
            span { class: "dxf-ico dxf-ico-sm", dangerous_inner_html: super::icons::SEARCH }
            input {
                r#type: "search",
                aria_label: crate::i18n::text("Search messages", &[]),
                placeholder: crate::i18n::text("Search", &[]),
                maxlength: 200,
                value: text(),
                oninput: move |e| text.set(e.value()),
                onfocus: move |_| {
                    if panel().is_empty() {
                        panel.set("search");
                    }
                },
                onkeydown: move |e| {
                    if e.key() == Key::Escape {
                        panel.set("");
                    }
                },
            }
        }
        if !panel().is_empty() {
            div { class: "fixed inset-0 z-20", onclick: move |_| panel.set("") }
            // Anchored to the chat pane, not the header: `fixed` inside a grid
            // panel is positioned against the panel anyway (trap 22).
            div {
                class: "dxf-pop-in absolute z-30 flex flex-col bg-[var(--panel-solid)] border border-[var(--border)] rounded-xl shadow-lg text-xs text-[var(--text)]",
                style: "top: 3.25rem; right: 0.75rem; width: min(30rem, calc(100% - 1.5rem)); max-height: 70%;",
                div { class: "h-10 px-3 flex items-center justify-between border-b border-[var(--border)] shrink-0",
                    span { class: "text-[11px] uppercase tracking-wider text-[var(--text-dim)]", {crate::i18n::label(title)} }
                    button {
                        r#type: "button",
                        class: "w-7 h-7 flex items-center justify-center rounded-lg text-[var(--text-muted)] hover:text-[var(--text)] hover:bg-white/[0.04] transition-colors",
                        title: crate::i18n::text("Close", &[]),
                        onclick: move |_| panel.set(""),
                        span { class: "block w-4 h-4", dangerous_inner_html: super::icons::CLOSE }
                    }
                }
                div { class: "flex-1 min-h-0 overflow-y-auto p-3 flex flex-col gap-3",
                    if let Some(error) = error() { p { class: "text-[var(--danger)]", {crate::i18n::message(&(error).to_string())} } }
                    if panel() == "search" {
                        form { class: "flex flex-col gap-2",
                            onsubmit: { let mut search = search.clone(); move |e: FormEvent| { e.prevent_default(); search(0, false); } },
                            select { class: INPUT, value: author(), onchange: move |e| author.set(e.value()),
                                option { value: "", {crate::i18n::text("Any author", &[])} }
                                for (key, name) in authors { option { value: key, "{name}" } }
                            }
                            div { class: "flex gap-2",
                                label { class: "flex-1 min-w-0 flex flex-col gap-1 text-[var(--text-dim)]", {crate::i18n::text("From (UTC)", &[])},
                                    input { class: INPUT, r#type: "date", value: after(), oninput: move |e| after.set(e.value()) } }
                                label { class: "flex-1 min-w-0 flex flex-col gap-1 text-[var(--text-dim)]", {crate::i18n::text("Through (UTC)", &[])},
                                    input { class: INPUT, r#type: "date", value: before(), oninput: move |e| before.set(e.value()) } }
                            }
                            div { class: "flex items-center gap-4 text-[var(--text-muted)]",
                                label { class: "flex items-center gap-1.5 cursor-pointer",
                                    input { r#type: "checkbox", style: "accent-color: var(--accent);", checked: files(), onchange: move |e| files.set(e.checked()) }
                                    {crate::i18n::text("Has attachment", &[])} }
                                if !is_dm {
                                    label { class: "flex items-center gap-1.5 cursor-pointer",
                                        input { r#type: "checkbox", style: "accent-color: var(--accent);", checked: pins(), onchange: move |e| pins.set(e.checked()) }
                                        {crate::i18n::text("Pinned", &[])} }
                                }
                                button { r#type: "submit", class: "dxf-cta dxf-btn-sm ml-auto", {crate::i18n::text("Search", &[])} }
                            }
                        }
                    }
                    if panel() == "search" || panel() == "pins" {
                        if let Some(results) = results {
                            if results.is_empty() {
                                p { class: "py-4 text-center text-[var(--text-dim)]",
                                    if panel() == "pins" { crate::app::PeekingGnome {} }
                                    if panel() == "pins" { {crate::i18n::text("Nothing is pinned here.", &[])} } else { {crate::i18n::text("No matching messages.", &[])} }
                                }
                            }
                            div { class: "flex flex-col border-t border-[var(--border)] pt-2",
                                for message in &results {
                                    {
                                        let target = (channel_id, message.id, message.created_at.timestamp_millis());
                                        rsx! {
                                            super::chat::MessageRow { key: "{message.id}", message: message.clone(), grouped: false,
                                                on_jump: move |_| {
                                                    state.write().message_jump = Some(target);
                                                    panel.set("");
                                                } }
                                        }
                                    }
                                }
                            }
                            if offset() > 0 || results.len() == crate::message_search::PAGE as usize {
                                div { class: "flex justify-center gap-2",
                                    if offset() > 0 { button { class: SECONDARY, onclick: { let mut search = search.clone(); move |_| search(offset().saturating_sub(100), panel() == "pins") }, {crate::i18n::text("Newer", &[])} } }
                                    if results.len() == crate::message_search::PAGE as usize { button { class: SECONDARY, onclick: { let mut search = search.clone(); move |_| search(offset() + 100, panel() == "pins") }, {crate::i18n::text("Older", &[])} } }
                                }
                            }
                        } else if request().is_some() {
                            p { class: "py-4 text-center text-[var(--text-dim)]", {crate::i18n::text("Searching…", &[])} }
                        }
                    }
                }
            }
        }
    }
}

const INPUT: &str = "w-full min-w-0 bg-[var(--panel2)] border border-[var(--border)] focus:border-[var(--accent)] rounded-lg px-2.5 py-1.5 text-xs text-[var(--text)] outline-none transition-colors";
const SECONDARY: &str = "shrink-0 rounded-lg px-3 py-1 text-xs text-[var(--text-muted)] border border-[var(--border)] hover:text-[var(--accent-strong)] hover:border-[var(--accent)] transition-colors";

/// The chat header's ⋮: Pinned messages, Saved messages and Start an activity.
#[component]
pub(super) fn ChatMore(pins: Option<Signal<u32>>, is_dm: bool) -> Element {
    let saved = try_consume_context::<super::bookmarks::Panel>();
    let activity = try_consume_context::<super::activities::ActivityPicker>()
        .filter(|a| !is_dm && !(a.mobile)());
    let mut menu = use_signal(|| None::<super::shell::At>);
    let anchor = super::shell::use_anchor();
    if pins.is_none() && saved.is_none() && activity.is_none() {
        return rsx! {};
    }
    let label = crate::i18n::text("More", &[]);
    rsx! {
        button {
            r#type: "button",
            class: "dxf-icon-btn",
            aria_label: "{label}",
            title: "{label}",
            aria_haspopup: "menu",
            aria_expanded: menu().is_some().to_string(),
            onmounted: move |e| {
                let mut a = anchor;
                a.set(Some(e.data()));
            },
            onclick: move |_| super::shell::open_at(anchor, menu, false),
            span { class: "dxf-ico", dangerous_inner_html: super::icons::MORE_VERTICAL }
        }
        if let Some(at) = menu() {
            super::shell::Menu {
                id: "dxf-chat-more",
                at,
                label: "{label}",
                on_close: move |_| menu.set(None),
                if let Some(mut pins) = pins {
                    super::shell::MenuItem {
                        label: crate::i18n::text("Pinned messages", &[]),
                        icon: super::icons::PIN,
                        onclick: move |_| {
                            menu.set(None);
                            pins += 1;
                        },
                    }
                }
                if let Some(super::bookmarks::Panel(mut open)) = saved {
                    super::shell::MenuItem {
                        label: crate::i18n::text("Saved messages", &[]),
                        icon: super::icons::BOOKMARK,
                        onclick: move |_| {
                            menu.set(None);
                            open.set(true);
                        },
                    }
                }
                if let Some(super::activities::ActivityPicker { mut open, .. }) = activity {
                    super::shell::MenuItem {
                        label: crate::i18n::text("Start an activity", &[]),
                        icon: super::icons::DICE,
                        onclick: move |_| {
                            menu.set(None);
                            open.set(true);
                        },
                    }
                }
            }
        }
    }
}

/// Shows or hides the Members panel; the chat takes its room (`workspace_layout::absorb`).
#[component]
pub(super) fn MembersToggle() -> Element {
    let mut settings = use_context::<Signal<crate::settings::ClientSettings>>();
    let shown = !settings.read().hide_members_panel;
    let label = if shown {
        crate::i18n::text("Hide members", &[])
    } else {
        crate::i18n::text("Show members", &[])
    };
    rsx! {
        button {
            r#type: "button",
            class: "dxf-icon-btn",
            aria_label: "{label}",
            title: "{label}",
            aria_pressed: shown.to_string(),
            onclick: move |_| {
                let mut next = settings.peek().clone();
                next.hide_members_panel = !next.hide_members_panel;
                settings.set(next.clone());
                crate::settings::save(&next);
            },
            span { class: "dxf-ico", dangerous_inner_html: super::icons::USERS }
        }
    }
}

#[component]
pub(super) fn ToolButton(
    icon: &'static str,
    #[props(into)] title: String,
    active: bool,
    on_click: EventHandler<()>,
    #[props(default)] tip_side: Option<&'static str>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: if active {
                "relative w-8 h-8 flex items-center justify-center rounded-lg border border-[var(--accent)] bg-[var(--panel2)] text-[var(--accent-strong)] transition-colors"
            } else {
                "relative w-8 h-8 flex items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--panel2)] text-[var(--text-muted)] hover:text-[var(--accent-strong)] hover:border-[var(--accent)] transition-colors"
            },
            "data-tip": "{title}",
            "data-tip-side": tip_side,
            aria_label: "{title}",
            aria_pressed: active,
            onclick: move |_| on_click.call(()),
            span { class: "block w-4 h-4", dangerous_inner_html: icon }
        }
    }
}

#[component]
pub(super) fn FileAttachment(attachment: Attachment) -> Element {
    let mut state = use_app_state();
    let mut busy = use_signal(|| false);
    let mut download_error = use_signal(|| None::<String>);
    let mut now = use_signal(|| chrono::Utc::now().timestamp_millis());
    use_future(move || async move {
        loop {
            gromi_rt::time::sleep(std::time::Duration::from_secs(30)).await;
            now.set(chrono::Utc::now().timestamp_millis());
        }
    });
    let expired = attachment.expires_ms.is_some_and(|ms| ms <= now());
    let file_type = attachment
        .name
        .rsplit_once('.')
        .filter(|(name, extension)| {
            !name.is_empty()
                && !extension.is_empty()
                && extension.len() <= 5
                && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .map(|(_, extension)| extension.to_ascii_uppercase())
        .unwrap_or_else(|| "FILE".into());
    let size = attachment_size(attachment.bytes);
    let expiry = attachment
        .expires_ms
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|date| {
            format!(
                "Expires {}",
                date.with_timezone(&chrono::Local).format("%b %d, %Y")
            )
        });
    rsx! {
        div {
            class: "dxf-file-card",
            "data-expired": expired,
            role: "group",
            aria_label: crate::i18n::text("File attachment: {0}", &[(attachment . name).to_string()]),
            div { class: "dxf-file-type", aria_hidden: "true",
                span { dangerous_inner_html: super::icons::FILE }
                span { "{file_type}" }
            }
            div { class: "dxf-file-info",
                div { class: "dxf-file-name", title: "{attachment.name}", "{attachment.name}" }
                div { class: "dxf-file-meta",
                    span { "{size}" }
                    if expired { span { class: "dxf-file-expired", {crate::i18n::text("File expired", &[])} } }
                    else if let Some(expiry) = expiry { span { "{expiry}" } }
                }
            }
            button {
                class: "dxf-file-download",
                r#type: "button",
                disabled: busy() || expired,
                aria_label: crate::i18n::text("Download {0}", &[(attachment . name).to_string()]),
                aria_busy: busy(),
                title: if expired { crate::i18n::text("This file has expired", &[]) } else { crate::i18n::text("Save a copy to your computer", &[]) },
                onclick: move |_| {
                if busy() || expired { return; }
                busy.set(true);
                download_error.set(None);
                let attachment = attachment.clone();
                spawn(async move {
                    let result: Result<(), String> = async {
                        let Some(path) = crate::file_dialog::save_file(&attachment.name).await? else { return Ok::<(), String>(()); };
                        let mut data = None;
                        for _ in 0..100 {
                            if attachment.expires_ms.is_some_and(|ms| ms <= chrono::Utc::now().timestamp_millis()) { return Err("File expired".into()); }
                            data = state.read().media_src(&attachment.media).map(str::to_owned);
                            if data.is_some() { break; }
                            gromi_rt::time::sleep(std::time::Duration::from_millis(200)).await;
                        }
                        let data = data.ok_or("The file is unavailable or expired.")?;
                        let payload = data.strip_prefix("data:application/octet-stream;base64,").ok_or("Invalid file data")?;
                        let bytes = base64::engine::general_purpose::STANDARD.decode(payload).map_err(|_| "Invalid file data")?;
                        if bytes.len() as u64 != attachment.bytes || bytes.len() > crate::protocol::MAX_GUILD_UPLOAD_BYTES { return Err("Invalid file size".into()); }
                        gromi_rt::task::spawn_blocking(move || {
                            save_download(&path, &bytes)?;
                            open_download_folder(&path).map_err(|e| format!("The file was saved, but its folder could not be opened: {e}"))
                        }).await.map_err(|e| e.to_string())??;
                        Ok(())
                    }.await;
                    if let Err(error) = result {
                        download_error.set(Some(error.clone()));
                        state.write().error_toast = Some(error);
                    }
                    busy.set(false);
                });
            },
                span { aria_hidden: "true", dangerous_inner_html: super::icons::DOWNLOAD }
                if busy() { {crate::i18n::text("Downloading…", &[])} } else { {crate::i18n::text("Download", &[])} }
            }
            if let Some(error) = download_error() {
                p { class: "dxf-file-error", role: "alert", {crate::i18n::message(&(error).to_string())} }
            }
        }
    }
}

#[component]
pub(super) fn SaveImage(target: super::image_view::Original, name: Option<String>) -> Element {
    use super::image_view::Original;
    let mut state = use_app_state();
    let mut busy = use_signal(|| false);
    let label = crate::i18n::text(
        if busy() {
            "Downloading…"
        } else {
            "Save image as…"
        },
        &[],
    );
    rsx! {
        button {
            r#type: "button",
            class: "w-7 h-7 rounded-md border border-[var(--border)] bg-[var(--panel-solid)] text-[var(--text-muted)] hover:text-[var(--accent-strong)] hover:border-[var(--accent)] flex items-center justify-center transition-colors",
            title: label.clone(), aria_label: label,
            "data-context-action": "save-image",
            disabled: busy(),
            onclick: move |event| {
                event.stop_propagation();
                if busy() { return; }
                busy.set(true);
                let target = target.clone();
                let name = name.clone();
                spawn(async move {
                    let result: Result<(), String> = async {
                        let data = match target {
                            Original::Dm { owner, descriptor } => {
                                if descriptor.view_once { return Ok(()); }
                                std::sync::Arc::new(crate::nostr::dm_image::load_original(&owner, &descriptor).await?)
                            }
                            Original::Community(address) => {
                                let mut data = None;
                                for _ in 0..100 {
                                    data = state.read().media_src_shared(&address);
                                    if data.is_some() { break; }
                                    gromi_rt::time::sleep(std::time::Duration::from_millis(200)).await;
                                }
                                data.ok_or("The file is unavailable or expired.")?
                            }
                        };
                        let (title, bytes) = gromi_rt::task::spawn_blocking(move || {
                            let bytes = crate::chat_image::data_url_bytes(&data)?;
                            let title = image_title(name.as_deref(), &bytes)?;
                            Ok::<_, String>((title, bytes))
                        }).await.map_err(|e| e.to_string())??;
                        if let Some(path) = crate::file_dialog::save_file(&title).await? {
                            gromi_rt::task::spawn_blocking(move || save_download(&path, &bytes))
                                .await.map_err(|e| e.to_string())??;
                        }
                        Ok(())
                    }.await;
                    if let Err(error) = result { state.write().error_toast = Some(error); }
                    busy.set(false);
                });
            },
            span { aria_hidden: "true", dangerous_inner_html: super::icons::DOWNLOAD }
        }
    }
}

// Suggest the actual image type even if the incoming filename claims another extension.
fn image_title(name: Option<&str>, bytes: &[u8]) -> Result<String, String> {
    let ext = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(image::ImageFormat::WebP) => "webp",
        _ => return Err("Invalid image.".into()),
    };
    let base = name
        .unwrap_or_default()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let clean: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
        .take(56)
        .collect();
    let stem = clean.trim_matches([' ', '.']);
    let reserved = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let stem = if stem.is_empty()
        || matches!(reserved.as_str(), "AUX" | "CON" | "PRN" | "NUL")
        || (reserved.len() == 4
            && (reserved.starts_with("COM") || reserved.starts_with("LPT"))
            && reserved.as_bytes()[3].is_ascii_digit())
    {
        "image"
    } else {
        stem
    };
    Ok(format!("{stem}.{ext}"))
}

pub(super) fn attachment_size(bytes: u64) -> String {
    if bytes < 1000 {
        format!("{bytes} B")
    } else if bytes < 1_000_000 {
        format!("{:.1} KB", bytes as f64 / 1000.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

/// The browser saves it where its own settings say; `path` is only the name.
#[cfg(target_family = "wasm")]
pub(super) fn save_download(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    crate::file_dialog::download(path, bytes);
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn save_download(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    mark_download(path).map_err(|e| format!("Couldn't mark this download as untrusted: {e}"))?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
pub(super) fn mark_download(path: &std::path::Path) -> std::io::Result<()> {
    let mut zone = path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    std::fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")
}

fn download_folder(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let parent = path
        .parent()
        .ok_or("The download has no destination folder.")?;
    let folder = std::path::absolute(parent).map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err("The download folder is unavailable.".into());
    }
    Ok(folder)
}

fn open_download_folder(path: &std::path::Path) -> Result<(), String> {
    if cfg!(target_family = "wasm") {
        return Ok(());
    }
    open_folder(&download_folder(path)?)
}

pub(crate) fn open_folder(folder: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
        };
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};
        let folder: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = ShellExecuteW(
                None,
                w!("explore"),
                PCWSTR(folder.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if initialized {
                CoUninitialize();
            }
            if result.0 as isize <= 32 {
                return Err("Windows Explorer could not open the folder.".into());
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut c = std::process::Command::new("/usr/bin/open");
            c.arg("--");
            c
        };
        #[cfg(not(target_os = "macos"))]
        let mut command = std::process::Command::new("xdg-open");
        let mut child = command.arg(folder).spawn().map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_attachments_keep_their_exact_size() {
        assert_eq!(attachment_size(38), "38 B");
        assert_eq!(attachment_size(1000), "1.0 KB");
    }

    #[test]
    fn image_names_use_the_bytes_and_never_a_remote_path() {
        let png = b"\x89PNG\r\n\x1a\n";
        assert_eq!(image_title(Some("../foto.exe"), png).unwrap(), "foto.png");
        assert_eq!(image_title(Some("NUL.png"), png).unwrap(), "image.png");
        assert_eq!(image_title(None, png).unwrap(), "image.png");
        assert!(image_title(Some("foto.jpg"), b"plain text").is_err());
    }

    #[test]
    fn executable_downloads_only_reveal_their_parent_folder() {
        let folder = std::env::temp_dir().join(format!("gromi download {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("untrusted & payload.exe");
        assert_eq!(download_folder(&file).unwrap(), folder);
        std::fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn unavailable_download_folders_cannot_be_opened() {
        let path = std::env::temp_dir()
            .join(uuid::Uuid::new_v4().to_string())
            .join("payload.exe");
        assert!(download_folder(&path).is_err());
    }
}
