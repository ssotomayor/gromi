//! Mounted at the workspace root, not in the voice panel: that panel sits in a
//! grid item, and a raised one traps `position: fixed` children (trap 22).

use gromi_rt::clock::Instant;
use std::sync::Arc;

use dioxus::prelude::*;

use crate::features::voice::use_voice_tx;
use crate::protocol::{
    GuildSound, Id, MAX_SOUND_BYTES, MAX_SOUND_NAME_LEN, MAX_SOUND_SECS, MAX_SOUNDS_PER_GUILD,
    Permission,
};
use crate::state::{AppState, use_app_state, use_gateway};

use crate::sound_admin::{self, UPLOAD_SPACING, checked, preview, sound_groups, stem_of};
use crate::voice_controls::CHIP_SHOWN_FOR;

#[component]
pub fn SoundboardPanel() -> Element {
    let mut state = use_app_state();
    let in_voice = use_memo(move || state.read().voice_guild().is_some());
    use_effect(move || {
        if !in_voice() && state.peek().soundboard_open {
            state.write().soundboard_open = false;
        }
    });

    let guild = state
        .read()
        .voice_guild()
        .filter(|_| state.read().soundboard_open);
    // A one-element list, so moving to another guild's call remounts it (trap 6).
    rsx! {
        for guild_id in guild {
            SoundboardPopover { key: "{guild_id}", guild_id }
        }
    }
}

const POPOVER_W: f64 = 440.0;

#[component]
fn SoundboardPopover(guild_id: Id) -> Element {
    let mut state = use_app_state();
    let settings = use_context::<Signal<crate::settings::ClientSettings>>();
    let gateway = use_gateway();
    let voice = use_voice_tx();
    let mut last_play = use_signal(|| None::<Instant>);
    let mut filter = use_signal(String::new);
    // Held while a search narrows the list: the popover opens upward from its
    // bottom edge, so shrinking would move every button under the pointer.
    let mut natural_height = use_signal(|| None::<f64>);
    {
        let gw = gateway.clone();
        use_effect(move || crate::net::resolve_media(&mut state.write(), &gw.0));
    }
    let sounds = use_memo(move || state.read().sounds_of(guild_id).to_vec());
    let shown = use_memo(move || {
        sound_groups(
            &sounds.read(),
            &settings.read().soundboard_favorites,
            &filter.read(),
        )
    });
    let can_manage = state.read().can(guild_id, Permission::ManageGuild);
    let adjusting = state.read().soundboard_adjusting;
    let blocked = crate::voice_controls::sound_blocked(&state.read());

    // Opens above the button when there is room, since the voice bar sits low.
    let (x, y) = state.read().soundboard_anchor;
    let left = x - POPOVER_W / 2.0;
    let place = if y > 240.0 {
        format!("top:{:.0}px; transform:translateY(-100%);", y - 8.0)
    } else {
        format!("top:{:.0}px;", y + 44.0)
    };
    let held = natural_height()
        .filter(|_| !adjusting && !filter.read().trim().is_empty())
        .map(|h| format!(" height:{h:.0}px;"))
        .unwrap_or_default();
    let style = format!(
        "left:clamp(8px, {left:.0}px, calc(100vw - {:.0}px)); width:{POPOVER_W:.0}px; max-width:calc(100vw - 16px); {place}{held}",
        POPOVER_W + 8.0
    );

    rsx! {
        div {
            id: "dxf-soundboard",
            onpointerdown: move |e| e.stop_propagation(),
            class: "fixed z-[70] max-h-[50vh] flex flex-col bg-[var(--panel-solid)] border border-[var(--border)] rounded-lg shadow-xl overflow-hidden",
            style: "{style}",
            oncontextmenu: move |e: MouseEvent| {
                e.prevent_default();
                state.write().soundboard_adjusting = true;
            },
            onresize: move |e| {
                let searching = !filter.peek().trim().is_empty();
                if searching || state.peek().soundboard_adjusting {
                    return;
                }
                if let Ok(size) = e.get_border_box_size()
                    && *natural_height.peek() != Some(size.height)
                {
                    natural_height.set(Some(size.height));
                }
            },
            div { class: "h-8 pl-3 pr-1 flex items-center gap-2 border-b border-[var(--border)] shrink-0 select-none",
                span { class: "text-xs font-semibold text-[var(--text)] flex-1 truncate",
                    if adjusting { {crate::i18n::text("Soundboard volume", &[])} } else { {crate::i18n::text("Soundboard", &[])} }
                }
                if can_manage && !adjusting {
                    button {
                        class: "[&>svg]:pointer-events-none [&>svg]:w-3.5 [&>svg]:h-3.5 w-6 h-6 flex items-center justify-center rounded text-[var(--text-dim)] hover:text-[var(--accent-strong)] transition-colors",
                        title: crate::i18n::text("Add sounds", &[]),
                        aria_label: crate::i18n::text("Add sounds", &[]),
                        onclick: move |_| {
                            let mut s = state.write();
                            s.soundboard_open = false;
                            s.guild_dialog = Some(crate::state::GuildDialog::Sounds(guild_id));
                        },
                        dangerous_inner_html: crate::features::icons::PLUS,
                    }
                }
                button {
                    class: "[&>svg]:pointer-events-none w-6 h-6 flex items-center justify-center rounded text-[var(--text-dim)] hover:text-[var(--text)] transition-colors",
                    title: if adjusting { crate::i18n::text("Back to the sounds", &[]) } else { crate::i18n::text("Volume — or right-click anywhere here", &[]) },
                    onclick: move |_| {
                        let now = !state.read().soundboard_adjusting;
                        state.write().soundboard_adjusting = now;
                    },
                    dangerous_inner_html: if adjusting {
                        crate::features::icons::SOUNDBOARD
                    } else {
                        crate::features::icons::SPEAKER
                    },
                }
            }
            if !adjusting && !sounds().is_empty() {
                div { class: "px-2 pt-2 shrink-0",
                    input {
                        class: "w-full bg-transparent border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--text)] focus:outline-none focus:border-[var(--accent)]",
                        aria_label: crate::i18n::text("Search sounds…", &[]),
                        placeholder: crate::i18n::text("Search sounds…", &[]),
                        value: "{filter}",
                        // `autofocus` is not honoured for an element added after load.
                        onmounted: move |e| async move {
                            let _ = e.set_focus(true).await;
                        },
                        oninput: move |e| filter.set(e.value()),
                    }
                }
            }
            div { class: "p-2 overflow-y-auto",
                if adjusting {
                    SoundboardVolume {}
                    div { class: "mt-1 text-[10px] text-[var(--text-dim)]",
                        {crate::i18n::text("How loud other people's sounds are for you, and yours to yourself.", &[])}
                    }
                } else {
                    if sounds().is_empty() {
                        div { class: "px-1 py-0.5 text-[11px] text-[var(--text-dim)]",
                            if can_manage {
                                {crate::i18n::text("No sounds yet — add them in guild settings, under Soundboard.", &[])}
                            } else {
                                {crate::i18n::text("This guild has no sounds yet.", &[])}
                            }
                        }
                    }
                    if !sounds().is_empty() && shown().iter().all(Vec::is_empty) {
                        div { class: "px-1 py-0.5 text-[11px] text-[var(--text-dim)]",
                            {crate::i18n::text("No sounds match your search.", &[])}
                        }
                    }
                    for (section, group) in shown().into_iter().enumerate() {
                        if !group.is_empty() {
                            if section == 0 || !shown()[0].is_empty() {
                                div { class: "px-1 py-1 text-[11px] font-semibold text-[var(--text-muted)]",
                                    {crate::i18n::text(if section == 0 { "Favorite sounds" } else { "Other sounds" }, &[])}
                                }
                            }
                            div { class: "grid grid-cols-3 gap-1.5",
                                for sound in group {
                                    {
                                        let id = sound.id;
                                        let favorite = settings.read().soundboard_favorites.contains(&id);
                                        let favorite_label = format!("{}: {}", crate::i18n::text(if favorite { "Remove sound from favorites" } else { "Add sound to favorites" }, &[]), sound.name);
                                        let ready = crate::voice_controls::blob_of(&state.read(), &sound).is_some();
                                        let cooling = crate::voice_controls::cooling(last_play());
                                        let gw = gateway.clone();
                                        let v = voice.clone();
                                        let title = match blocked {
                                            Some(why) => why.to_string(),
                                            None if !ready => "Loading…".to_string(),
                                            None => sound.name.clone(),
                                        };
                                        rsx! {
                                            div { key: "{id}", class: "dxf-sound-tile relative min-w-0",
                                                button {
                                                    r#type: "button",
                                                    class: "dxf-sound-play w-full min-w-0 text-[var(--text)] transition-colors disabled:opacity-40",
                                                    disabled: !ready || blocked.is_some() || cooling,
                                                    title: "{title}",
                                                    aria_label: "{sound.name}",
                                                    onclick: move |_| {
                                                        if crate::voice_controls::cooling(last_play()) {
                                                            return;
                                                        }
                                                        last_play.set(Some(Instant::now()));
                                                        crate::voice_controls::play(state, gw.clone(), v.clone(), sound.clone());
                                                    },
                                                    if let Some(emoji) = sound.emoji.clone() {
                                                        span { class: "dxf-sound-emoji",
                                                            crate::features::chat::EmojiText { text: emoji, guild_id: Some(guild_id), compact: true, untitled: true }
                                                        }
                                                    }
                                                    span { class: "dxf-sound-name", "{sound.name}" }
                                                }
                                                button {
                                                    r#type: "button",
                                                    class: "dxf-sound-favorite",
                                                    style: if favorite { "color:var(--accent-strong)" } else { "color:var(--text-dim)" },
                                                    aria_pressed: "{favorite}",
                                                    title: crate::i18n::text(if favorite { "Remove sound from favorites" } else { "Add sound to favorites" }, &[]),
                                                    aria_label: favorite_label,
                                                    onclick: move |e| {
                                                        e.stop_propagation();
                                                        sound_admin::toggle_favorite(settings, id);
                                                    },
                                                    if favorite { "★" } else { "☆" }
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
    }
}

#[component]
pub fn SoundboardVolume() -> Element {
    let state = use_app_state();
    let voice = use_voice_tx();
    let settings = use_context::<Signal<crate::settings::ClientSettings>>();
    let pct = state.read().soundboard_volume;
    rsx! {
        div { class: "flex items-center gap-2",
            input {
                r#type: "range",
                min: "0",
                max: "100",
                value: "{pct}",
                class: "flex-1 accent-[var(--accent)]",
                title: crate::i18n::text("Soundboard volume — only changes what you hear", &[]),
                aria_label: crate::i18n::text("Soundboard playback volume", &[]),
                oninput: move |e| {
                    let v: u32 = e.value().parse().unwrap_or(pct);
                    crate::audio_settings::set_soundboard_volume(state, settings, &voice, v);
                },
                onchange: move |_| crate::settings::save(&settings.read()),
            }
            span { class: "text-[10px] text-[var(--text-dim)] w-8 text-right", "{pct}%" }
        }
    }
}

/// What someone just played, beside their name in the voice channel.
#[component]
pub fn SoundChip(pubkey: String) -> Element {
    let mut state = use_app_state();
    let recent = {
        let pk = pubkey.clone();
        use_memo(move || state.read().recent_sounds.get(&pk).cloned())
    };
    {
        let pk = pubkey.clone();
        use_effect(move || {
            let Some((_, at)) = recent() else { return };
            let pk = pk.clone();
            spawn(async move {
                gromi_rt::time::sleep_until(gromi_rt::time::from_clock(at + CHIP_SHOWN_FOR)).await;
                let mut s = state.write();
                if s.recent_sounds.get(&pk).is_some_and(|(_, t)| *t == at) {
                    s.recent_sounds.remove(&pk);
                }
            });
        });
    }
    match recent().filter(|(_, at)| at.elapsed() < CHIP_SHOWN_FOR) {
        Some((name, _)) => rsx! {
            span {
                class: "text-[9px] text-[var(--accent-strong)] truncate min-w-0 max-w-[40%]",
                title: crate::i18n::text("played {0}", std::slice::from_ref(&(name))),
                "♪ {name}"
            }
        },
        None => rsx! {},
    }
}

fn preview_sound(state: Signal<AppState>, sound: GuildSound) {
    spawn(sound_admin::preview_stored(state, sound));
}

/// Opens the emoji picker for one sound, anchored to itself.
#[component]
fn SoundEmojiButton(
    guild_id: Id,
    emoji: Option<String>,
    on_pick: EventHandler<Option<String>>,
    /// Lets a menu elsewhere open this picker.
    #[props(default)]
    opened: Option<Signal<bool>>,
) -> Element {
    let inner = use_signal(|| false);
    let mut open = opened.unwrap_or(inner);
    let id = use_hook(|| format!("sound-emoji-{}", uuid::Uuid::new_v4()));
    let label = crate::i18n::text("Choose an emoji for this sound", &[]);
    rsx! {
        div { class: "relative shrink-0",
            if open() {
                div { class: "fixed inset-0 z-20", onclick: move |_| open.set(false) }
            }
            button {
                r#type: "button",
                class: "dxf-sound-emoji-pick",
                title: "{label}",
                aria_label: "{label}",
                aria_expanded: "{open}",
                onclick: move |_| open.set(!open()),
                match emoji.clone() {
                    Some(text) => rsx! {
                        crate::features::chat::EmojiText { text, guild_id: Some(guild_id), compact: true, untitled: true }
                    },
                    None => rsx! { span { class: "dxf-sound-emoji-none", dangerous_inner_html: crate::features::icons::SMILE } },
                }
            }
            if open() {
                crate::features::chat::SoundEmojiPicker {
                    id: id.clone(),
                    guild_id,
                    clearable: emoji.is_some(),
                    on_pick: move |picked| {
                        open.set(false);
                        on_pick.call(picked);
                    },
                    on_close: move |_| open.set(false),
                }
            }
        }
    }
}

#[derive(Clone)]
struct PendingSound {
    key: u64,
    name: String,
    emoji: Option<String>,
    data_url: String,
    secs: f32,
    pcm: Arc<[f32]>,
}

/// Uploading is gated on Manage guild, not Manage emojis: a guild hands the
/// emoji grant out more freely, and a sound is played into every call.
#[component]
pub fn SoundSettings(guild_id: Id) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();
    {
        let gw = gateway.clone();
        use_effect(move || crate::net::resolve_media(&mut state.write(), &gw.0));
    }

    let sounds = use_memo(move || state.read().sounds_of(guild_id).to_vec());
    let mut pending = use_signal(Vec::<PendingSound>::new);
    let mut next_key = use_signal(|| 0_u64);
    let mut checking = use_signal(|| 0_usize);
    let mut adding = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut query = use_signal(String::new);
    let menu = use_signal(|| None::<Id>);

    let count = sounds().len();
    let room = MAX_SOUNDS_PER_GUILD.saturating_sub(count);
    let full = room == 0;
    let max_kb = MAX_SOUND_BYTES / 1024;
    let queued = pending().len();
    let names_ok = pending()
        .iter()
        .all(|p| crate::protocol::sound_name(&p.name).is_ok());
    let shown: Vec<GuildSound> = sounds()
        .into_iter()
        .filter(|s| crate::guild_settings_form::name_matches(&s.name, &query()))
        .collect();

    let submit_all = {
        let gateway = gateway.clone();
        move |_| {
            let waiting: Vec<_> = pending()
                .iter()
                .map(|p| (p.key, (p.name.clone(), p.data_url.clone(), p.emoji.clone())))
                .collect();
            let (keys, entries): (Vec<_>, Vec<_>) = waiting.into_iter().unzip();
            let sends = match sound_admin::batch(guild_id, room, &entries) {
                Ok(sends) => sends,
                Err(why) => {
                    error.set(Some(why));
                    return;
                }
            };
            if sends.is_empty() {
                return;
            }
            error.set(None);
            adding.set(true);
            let gw = gateway.clone();
            spawn(async move {
                for (i, (key, message)) in keys.into_iter().zip(sends).enumerate() {
                    if i > 0 {
                        gromi_rt::time::sleep(UPLOAD_SPACING).await;
                    }
                    gw.send(message);
                    pending.write().retain(|p| p.key != key);
                }
                adding.set(false);
            });
        }
    };

    rsx! {
        if full {
            div { class: "dxf-gs-banner-full", role: "status",
                {super::form_kit::icon(super::icons::ALERT)}
                span { class: "dxf-gs-grow",
                    strong { {crate::i18n::text("The soundboard is full.", &[])} }
                    " "
                    {crate::i18n::text("This guild has reached the sound limit. Remove one to add another.", &[])}
                }
            }
        }
        div { class: "dxf-gs-sound-head",
            p { class: "dxf-kit-help dxf-gs-grow",
                {crate::i18n::text("Anyone in a voice channel here can play these to everyone in it. MP3, OGG or WAV, up to {0} KB and {1} seconds each. Stored on this server.", &[(max_kb).to_string(), (MAX_SOUND_SECS).to_string()])}
            }
            if full {
                button { r#type: "button", class: "dxf-cta", disabled: true,
                    {super::form_kit::icon(super::icons::PLUS)}
                    {crate::i18n::text("Add sounds", &[])}
                }
            } else {
                label {
                    class: "dxf-cta",
                    title: crate::i18n::text("Choose one or more MP3, OGG or WAV files", &[]),
                    {super::form_kit::icon(super::icons::PLUS)}
                    if checking() > 0 {
                        {crate::i18n::text("Checking {0}…", &[(checking ()).to_string()])}
                    } else {
                        {crate::i18n::text("Add sounds", &[])}
                    }
                    input {
                        r#type: "file",
                        multiple: true,
                        accept: ".mp3,.ogg,.oga,.opus,.wav,audio/mpeg,audio/ogg,audio/opus,audio/wav",
                        class: "dxf-kit-file",
                        aria_label: crate::i18n::text("Choose one or more MP3, OGG or WAV files", &[]),
                        onchange: move |evt: FormEvent| {
                            let files = evt.files();
                            spawn(async move {
                                let mut skipped: Vec<String> = Vec::new();
                                for file in files {
                                    let file_name = file.name();
                                    let room_left =
                                        sound_admin::room_left(&state.peek(), guild_id, pending.peek().len());
                                    if room_left == 0 {
                                        skipped.push(format!("{file_name}: no room left"));
                                        continue;
                                    }
                                    let bytes = match file.read_bytes().await {
                                        Ok(b) => b.to_vec(),
                                        Err(_) => {
                                            skipped.push(format!("{file_name}: couldn't read it"));
                                            continue;
                                        }
                                    };
                                    checking.with_mut(|n| *n += 1);
                                    let result =
                                        gromi_rt::task::spawn_blocking(move || checked(bytes)).await;
                                    checking.with_mut(|n| *n = n.saturating_sub(1));
                                    match result {
                                        Ok(Ok((data_url, secs, pcm))) => {
                                            let key = next_key();
                                            next_key.set(key + 1);
                                            pending.write().push(PendingSound {
                                                key,
                                                name: stem_of(&file_name),
                                                emoji: None,
                                                data_url,
                                                secs,
                                                pcm,
                                            });
                                        }
                                        Ok(Err(why)) => skipped.push(format!("{file_name}: {why}")),
                                        Err(_) => {}
                                    }
                                }
                                error.set((!skipped.is_empty())
                                    .then(|| format!("Skipped {}.", skipped.join("; "))));
                            });
                        },
                    }
                }
            }
        }
        if queued == 0 && !full {
            p { class: "dxf-kit-help", {crate::i18n::text("Pick several at once; each gets a name and a preview before it is added.", &[])} }
        }

        if queued > 0 {
            super::form_kit::Card {
                icon_svg: super::icons::SOUNDBOARD,
                title: crate::i18n::text("{0} ready to add", &[(queued).to_string()]),
                ul { class: "dxf-gs-list",
                    for p in pending().iter().cloned() {
                        {
                            let key = p.key;
                            let pcm = p.pcm.clone();
                            let name_ok = crate::protocol::sound_name(&p.name).is_ok();
                            rsx! {
                                li { key: "{key}", class: "dxf-gs-list-row",
                                    button {
                                        r#type: "button",
                                        class: "dxf-gs-play",
                                        title: crate::i18n::text("Preview — only you hear it", &[]),
                                        aria_label: crate::i18n::text("Preview — only you hear it", &[]),
                                        onclick: move |_| preview(&state.peek(), pcm.clone()),
                                        {super::form_kit::icon(super::icons::PLAY)}
                                    }
                                    SoundEmojiButton {
                                        guild_id,
                                        emoji: p.emoji.clone(),
                                        on_pick: move |emoji| {
                                            if let Some(entry) = pending.write().iter_mut().find(|q| q.key == key) {
                                                entry.emoji = emoji;
                                            }
                                        },
                                    }
                                    input {
                                        class: "dxf-input dxf-gs-grow",
                                        aria_label: crate::i18n::text("Sound name", &[]),
                                        aria_invalid: "{!name_ok}",
                                        placeholder: crate::i18n::text("name", &[]),
                                        maxlength: MAX_SOUND_NAME_LEN as i64,
                                        value: "{p.name}",
                                        oninput: move |e| {
                                            if let Some(entry) = pending.write().iter_mut().find(|q| q.key == key) {
                                                entry.name = e.value();
                                            }
                                        },
                                    }
                                    span { class: "dxf-gs-dim dxf-kit-mono dxf-gs-nowrap", {crate::i18n::text("{0} s", &[format!("{0:.1}" , p . secs)])} }
                                    button {
                                        r#type: "button",
                                        class: "dxf-kit-icon-btn",
                                        title: crate::i18n::text("Don't add this one", &[]),
                                        aria_label: crate::i18n::text("Don't add this one", &[]),
                                        onclick: move |_| pending.write().retain(|q| q.key != key),
                                        {super::form_kit::icon(super::icons::CLOSE)}
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "dxf-gs-row",
                    button {
                        r#type: "button",
                        class: "dxf-cta",
                        disabled: adding() || !names_ok || queued > room,
                        onclick: submit_all,
                        if adding() {
                            {crate::i18n::text("Adding…", &[])}
                        } else if queued == 1 {
                            {crate::i18n::text("Add 1 sound", &[])}
                        } else {
                            {crate::i18n::plural("Add {0} sound", "Add {0} sounds", queued)}
                        }
                    }
                    button {
                        r#type: "button",
                        class: "dxf-btn-quiet",
                        disabled: adding(),
                        onclick: move |_| pending.set(Vec::new()),
                        {crate::i18n::text("Clear", &[])}
                    }
                }
            }
        }
        if let Some(e) = error() {
            p { class: "dxf-kit-error", role: "alert", {crate::i18n::message(&(e).to_string())} }
        }

        if sounds().is_empty() {
            p { class: "dxf-kit-help dxf-gs-empty", {crate::i18n::text("No sounds yet.", &[])} }
        } else {
            div { class: "dxf-gs-search-row",
                label { class: "dxf-gs-search",
                    {super::form_kit::icon(super::icons::SEARCH)}
                    input {
                        r#type: "search",
                        class: "dxf-gs-search-input",
                        aria_label: crate::i18n::text("Find a sound", &[]),
                        placeholder: crate::i18n::text("Find a sound", &[]),
                        value: "{query}",
                        oninput: move |e| query.set(e.value()),
                    }
                }
                span { class: "dxf-kit-help", {crate::i18n::text("Showing {0} of {1}", &[shown.len().to_string(), count.to_string()])} }
            }
            ul { class: "dxf-gs-sound-grid",
                for sound in shown.iter().cloned() {
                    SoundTile { key: "{sound.id}", guild_id, sound, menu }
                }
            }
        }
    }
}

/// One stored sound: play, its emoji, its name, and ⋮ for Rename, Change emoji and Remove.
#[component]
fn SoundTile(guild_id: Id, sound: GuildSound, menu: Signal<Option<Id>>) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();
    let mut renaming = use_signal(|| false);
    let mut rename_draft = use_signal(String::new);
    let picking_emoji = use_signal(|| false);
    let id = sound.id;
    let ready = crate::voice_controls::blob_of(&state.read(), &sound).is_some();
    let adder = state.read().display_name(&sound.added_by);
    let line =
        crate::features::guild_settings::provenance(&sound.added_by, &adder, sound.created_ms);
    let menu_open = menu() == Some(id);
    let menu_id = format!("dxf-gs-sound-menu-{id}");
    let to_preview = sound.clone();
    let kept = sound.clone();
    let emoji_name = sound.name.clone();
    let gw_emoji = gateway.clone();
    let gw_ren = gateway.clone();
    let gw_del = gateway.clone();
    let save_rename = use_callback(move |()| {
        if sound_admin::rename(&gw_ren, &kept, &rename_draft()) {
            renaming.set(false);
        }
    });
    let close_menu = move || {
        let mut menu = menu;
        menu.set(None);
    };

    rsx! {
        li { class: "dxf-gs-sound-tile", "data-open": "{menu_open}",
            button {
                r#type: "button",
                class: "dxf-gs-play",
                title: if ready { crate::i18n::text("Preview — only you hear it", &[]) } else { crate::i18n::text("Loading…", &[]) },
                aria_label: crate::i18n::text("Play {0}", std::slice::from_ref(&sound.name)),
                disabled: !ready,
                onclick: move |_| preview_sound(state, to_preview.clone()),
                {super::form_kit::icon(super::icons::PLAY)}
            }
            SoundEmojiButton {
                guild_id,
                emoji: sound.emoji.clone(),
                opened: picking_emoji,
                on_pick: move |emoji: Option<String>| {
                    // Shown at once; the server's list replaces it, and a server
                    // too old to store an emoji takes it away again.
                    sound_admin::set_emoji(state, &gw_emoji, guild_id, id, emoji_name.clone(), emoji);
                },
            }
            if renaming() {
                input {
                    class: "dxf-input dxf-gs-grow",
                    aria_label: crate::i18n::text("New name for {0}", std::slice::from_ref(&sound.name)),
                    maxlength: MAX_SOUND_NAME_LEN as i64,
                    value: "{rename_draft}",
                    autofocus: true,
                    oninput: move |ev| rename_draft.set(ev.value()),
                    onkeydown: move |ev: KeyboardEvent| match ev.key() {
                        Key::Enter => save_rename.call(()),
                        Key::Escape => {
                            ev.stop_propagation();
                            renaming.set(false);
                        }
                        _ => {}
                    },
                }
                button {
                    r#type: "button",
                    class: "dxf-kit-icon-btn",
                    aria_label: crate::i18n::text("Save", &[]),
                    title: crate::i18n::text("Save", &[]),
                    onclick: move |_| save_rename.call(()),
                    {super::form_kit::icon(super::icons::CHECK)}
                }
            } else {
                span { class: "dxf-gs-sound-text",
                    span { class: "dxf-gs-strong dxf-gs-ellipsis", "{sound.name}" }
                    if let Some(line) = line {
                        span { class: "dxf-gs-dim dxf-gs-ellipsis", title: "{sound.added_by}", "{line}" }
                    }
                }
                button {
                    r#type: "button",
                    class: "dxf-kit-icon-btn",
                    aria_label: crate::i18n::text("More for {0}", std::slice::from_ref(&sound.name)),
                    aria_haspopup: "menu",
                    aria_expanded: "{menu_open}",
                    aria_controls: "{menu_id}",
                    onclick: move |_| {
                        let mut menu = menu;
                        menu.set(if menu_open { None } else { Some(id) });
                        if !menu_open {
                            super::focus::focus_first(&format!("dxf-gs-sound-menu-{id}"));
                        }
                    },
                    {super::form_kit::icon(super::icons::MORE_VERTICAL)}
                }
            }
            if menu_open {
                div { class: "dxf-gs-menu-scrim", onclick: move |_| close_menu() }
                div {
                    id: "{menu_id}",
                    class: "dxf-gs-menu",
                    role: "menu",
                    onkeydown: move |e: KeyboardEvent| match e.key() {
                        Key::Escape => {
                            e.stop_propagation();
                            close_menu();
                        }
                        Key::ArrowDown => {
                            e.prevent_default();
                            super::focus::cycle_items(&format!("dxf-gs-sound-menu-{id}"), false);
                        }
                        Key::ArrowUp => {
                            e.prevent_default();
                            super::focus::cycle_items(&format!("dxf-gs-sound-menu-{id}"), true);
                        }
                        _ => {}
                    },
                    button {
                        r#type: "button",
                        class: "dxf-menu-item dxf-gs-menu-item",
                        role: "menuitem",
                        onclick: {
                            let current = sound.name.clone();
                            move |_| {
                                close_menu();
                                rename_draft.set(current.clone());
                                renaming.set(true);
                            }
                        },
                        {super::form_kit::icon(super::icons::PENCIL)}
                        {crate::i18n::text("Rename", &[])}
                    }
                    button {
                        r#type: "button",
                        class: "dxf-menu-item dxf-gs-menu-item",
                        role: "menuitem",
                        onclick: move |_| {
                            close_menu();
                            let mut p = picking_emoji;
                            p.set(true);
                        },
                        {super::form_kit::icon(super::icons::SMILE)}
                        {crate::i18n::text("Change emoji", &[])}
                    }
                    button {
                        r#type: "button",
                        class: "dxf-menu-item dxf-gs-menu-item dxf-gs-menu-danger",
                        role: "menuitem",
                        onclick: move |_| {
                            close_menu();
                            sound_admin::delete(&gw_del, guild_id, id);
                        },
                        {super::form_kit::icon(super::icons::TRASH)}
                        {crate::i18n::text("Remove", &[])}
                    }
                }
            }
        }
    }
}
