//! Guild settings' Emoji tab: everything here is sent when it is made.

use dioxus::html::HasFileData;
use dioxus::prelude::*;

use super::form_kit::{Card, icon};
use crate::guild_settings_form::{self as form, provenance};
use crate::protocol::{ClientMessage, Id, MAX_EMOJIS_PER_GUILD, MAX_SHORTCODE_LEN};
use crate::state::{use_app_state, use_gateway};

#[derive(Clone, PartialEq)]
struct PendingEmoji {
    key: u64,
    name: String,
    image: String,
}

#[component]
pub fn EmojiSettings(guild_id: Id) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();

    let emojis = use_memo(move || state.read().emojis_of(guild_id).to_vec());
    let mut pending = use_signal(Vec::<PendingEmoji>::new);
    let mut next_key = use_signal(|| 0_u64);
    let mut error = use_signal(|| None::<String>);
    let mut over = use_signal(|| false);
    let mut query = use_signal(String::new);
    let mut renaming = use_signal(|| None::<Id>);
    let mut rename_draft = use_signal(String::new);

    let count = emojis().len();
    let room = MAX_EMOJIS_PER_GUILD.saturating_sub(count);
    let full = room == 0;
    let shown: Vec<_> = emojis()
        .into_iter()
        .filter(|e| form::name_matches(&e.shortcode, &query()))
        .collect();

    let mut take = move |file_name: String, bytes: &[u8], mime: Option<String>| {
        if pending.peek().len() >= room {
            error.set(Some(crate::i18n::text(
                "This guild has reached the emoji limit. Remove one to add another.",
                &[],
            )));
            return;
        }
        match form::emoji_image(bytes, mime) {
            Ok(image) => {
                let key = *next_key.peek();
                next_key.set(key + 1);
                pending.write().push(PendingEmoji {
                    key,
                    name: form::emoji_name_from_file(&file_name),
                    image,
                });
            }
            Err(why) => error.set(Some(format!("{file_name}: {}", crate::i18n::label(why)))),
        }
    };

    let names_ok = pending().iter().all(|p| form::emoji_code(&p.name).is_ok());
    let add_all = {
        let gateway = gateway.clone();
        move |_| {
            let waiting = pending();
            let mut kept = Vec::new();
            for p in waiting {
                if form::add_emoji(&gateway, guild_id, &p.name, Some(p.image.clone())).is_err() {
                    kept.push(p);
                }
            }
            error.set(None);
            pending.set(kept);
        }
    };

    rsx! {
        if full {
            div { class: "dxf-gs-banner-full", role: "status",
                {icon(super::icons::ALERT)}
                span { {crate::i18n::text("This guild has reached the emoji limit. Remove one to add another.", &[])} }
            }
        } else {
            label {
                class: "dxf-gs-drop",
                "data-over": "{over}",
                ondragover: move |e: DragEvent| { e.prevent_default(); over.set(true); },
                ondragleave: move |_| over.set(false),
                ondrop: move |e: DragEvent| {
                    e.prevent_default();
                    over.set(false);
                    error.set(None);
                    for file in e.files() {
                        let path = file.path();
                        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        match crate::chat_image::read_dropped(&path) {
                            Some(bytes) => {
                                let mime = crate::agent_editor::picture_mime(&bytes).map(str::to_string);
                                take(file_name, &bytes, mime);
                            }
                            None => error.set(Some(format!("{file_name}: {}", crate::i18n::text("Couldn't read that file.", &[])))),
                        }
                    }
                },
                span { class: "dxf-gs-drop-icon", {icon(super::icons::IMAGE_PLUS)} }
                span { class: "dxf-gs-drop-text",
                    strong { {crate::i18n::text("Drop images here, or choose", &[])} }
                    span { class: "dxf-kit-help", {crate::i18n::text("PNG, JPEG, GIF or WebP, up to 256 KB. Each gets a name before it's added.", &[])} }
                }
                span { class: "dxf-btn-quiet", {crate::i18n::text("Choose images", &[])} }
                input {
                    class: "dxf-kit-file",
                    r#type: "file",
                    multiple: true,
                    accept: "image/*",
                    aria_label: crate::i18n::text("Choose images", &[]),
                    onchange: move |evt: FormEvent| {
                        let files = evt.files();
                        error.set(None);
                        spawn(async move {
                            for file in files {
                                let name = file.name();
                                match file.read_bytes().await {
                                    Ok(bytes) => take(name, &bytes, file.content_type()),
                                    Err(_) => error.set(Some(format!("{name}: {}", crate::i18n::text("Couldn't read that file.", &[])))),
                                }
                            }
                        });
                    },
                }
            }
        }
        if !pending().is_empty() {
            Card { icon_svg: super::icons::PENCIL, title: crate::i18n::text("Name them", &[]), sub: crate::i18n::text("Members type :name: to use them.", &[]),
                ul { class: "dxf-gs-list",
                    for p in pending().iter().cloned() {
                        {
                            let key = p.key;
                            let ok = form::emoji_code(&p.name).is_ok();
                            rsx! {
                                li { key: "{key}", class: "dxf-gs-list-row",
                                    img { class: "dxf-gs-emoji-small", src: "{p.image}", alt: "" }
                                    span { class: "dxf-gs-colon", ":" }
                                    input {
                                        class: "dxf-input dxf-kit-mono dxf-gs-grow",
                                        aria_label: crate::i18n::text("Emoji name", &[]),
                                        aria_invalid: "{!ok}",
                                        maxlength: MAX_SHORTCODE_LEN as i64,
                                        value: "{p.name}",
                                        oninput: move |e| {
                                            if let Some(entry) = pending.write().iter_mut().find(|q| q.key == key) {
                                                entry.name = e.value();
                                            }
                                        },
                                    }
                                    span { class: "dxf-gs-colon", ":" }
                                    button {
                                        r#type: "button",
                                        class: "dxf-kit-icon-btn",
                                        aria_label: crate::i18n::text("Don't add this one", &[]),
                                        title: crate::i18n::text("Don't add this one", &[]),
                                        onclick: move |_| pending.write().retain(|q| q.key != key),
                                        {icon(super::icons::CLOSE)}
                                    }
                                }
                            }
                        }
                    }
                }
                if !names_ok {
                    p { class: "dxf-kit-error", {crate::i18n::label(form::BAD_SHORTCODE)} }
                }
                div { class: "dxf-gs-row",
                    button {
                        r#type: "button",
                        class: "dxf-cta",
                        disabled: !names_ok,
                        onclick: add_all,
                        {icon(super::icons::PLUS)}
                        {crate::i18n::plural("Add {0} emoji", "Add {0} emoji", pending().len())}
                    }
                    button {
                        r#type: "button",
                        class: "dxf-btn-quiet",
                        onclick: move |_| pending.set(Vec::new()),
                        {crate::i18n::text("Clear", &[])}
                    }
                }
            }
        }
        if let Some(e) = error() {
            p { class: "dxf-kit-error", role: "alert", {crate::i18n::message(&e)} }
        }
        if emojis().is_empty() {
            p { class: "dxf-kit-help dxf-gs-empty", {crate::i18n::text("No custom emoji yet.", &[])} }
        } else {
            div { class: "dxf-gs-search-row",
                label { class: "dxf-gs-search",
                    {icon(super::icons::SEARCH)}
                    input {
                        r#type: "search",
                        class: "dxf-gs-search-input",
                        aria_label: crate::i18n::text("Find an emoji", &[]),
                        placeholder: crate::i18n::text("Find an emoji", &[]),
                        value: "{query}",
                        oninput: move |e| query.set(e.value()),
                    }
                }
                span { class: "dxf-kit-help", {crate::i18n::text("Showing {0} of {1}", &[shown.len().to_string(), count.to_string()])} }
            }
            ul { class: "dxf-gs-emoji-grid",
                for e in shown.iter().cloned() {
                    {
                        let url = crate::image_assets::cached_uri(&state.read().emoji_images, &e.image).unwrap_or_default();
                        let gw_del = gateway.clone();
                        let gw_ren = gateway.clone();
                        let gw_save = gateway.clone();
                        let id = e.id;
                        let code = e.shortcode.clone();
                        let is_renaming = renaming() == Some(id);
                        let adder = state.read().display_name(&e.added_by);
                        let line = provenance(&e.added_by, &adder, e.created_ms);
                        rsx! {
                            li { key: "{e.id}", class: "dxf-gs-emoji-tile",
                                if url.is_empty() {
                                    span { class: "dxf-gs-emoji-img dxf-gs-emoji-blank" }
                                } else {
                                    img { class: "dxf-gs-emoji-img", src: "{url}", alt: ":{code}:" }
                                }
                                if is_renaming {
                                    input {
                                        class: "dxf-input dxf-kit-mono dxf-gs-emoji-rename",
                                        aria_label: crate::i18n::text("New name for :{0}:", std::slice::from_ref(&code)),
                                        maxlength: MAX_SHORTCODE_LEN as i64,
                                        value: "{rename_draft}",
                                        autofocus: true,
                                        oninput: move |ev| rename_draft.set(ev.value()),
                                        onkeydown: move |ev: KeyboardEvent| {
                                            match ev.key() {
                                                Key::Enter => {
                                                    if form::rename_emoji(&gw_ren, guild_id, id, &rename_draft()) {
                                                        renaming.set(None);
                                                    }
                                                }
                                                Key::Escape => {
                                                    ev.stop_propagation();
                                                    renaming.set(None);
                                                }
                                                _ => {}
                                            }
                                        },
                                    }
                                    div { class: "dxf-gs-tile-actions dxf-gs-tile-shown",
                                        button {
                                            r#type: "button",
                                            class: "dxf-gs-tile-btn",
                                            aria_label: crate::i18n::text("Save", &[]),
                                            title: crate::i18n::text("Save", &[]),
                                            onclick: move |_| {
                                                if form::rename_emoji(&gw_save, guild_id, id, &rename_draft()) {
                                                    renaming.set(None);
                                                }
                                            },
                                            {icon(super::icons::CHECK)}
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-gs-tile-btn",
                                            aria_label: crate::i18n::text("Cancel", &[]),
                                            title: crate::i18n::text("Cancel", &[]),
                                            onclick: move |_| renaming.set(None),
                                            {icon(super::icons::CLOSE)}
                                        }
                                    }
                                } else {
                                    span { class: "dxf-gs-emoji-code dxf-kit-mono", title: ":{code}:", ":{code}:" }
                                    if let Some(line) = line.clone() {
                                        span { class: "dxf-gs-emoji-by", title: "{e.added_by}", "{line}" }
                                    }
                                    div { class: "dxf-gs-tile-actions",
                                        button {
                                            r#type: "button",
                                            class: "dxf-gs-tile-btn",
                                            aria_label: crate::i18n::text("Rename :{0}:", std::slice::from_ref(&code)),
                                            title: crate::i18n::text("Rename", &[]),
                                            onclick: move |_| {
                                                rename_draft.set(code.clone());
                                                renaming.set(Some(id));
                                            },
                                            {icon(super::icons::PENCIL)}
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-gs-tile-btn dxf-gs-tile-danger",
                                            aria_label: crate::i18n::text("Remove :{0}:", std::slice::from_ref(&e.shortcode)),
                                            title: crate::i18n::text("Remove", &[]),
                                            onclick: move |_| gw_del.send(ClientMessage::DeleteGuildEmoji {
                                                guild_id,
                                                emoji_id: id,
                                            }),
                                            {icon(super::icons::TRASH)}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
