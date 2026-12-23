use dioxus::prelude::*;

use crate::identity::discriminator;
use crate::state::{use_app_state, use_gateway};

use super::form_kit::{DialogHead, ProfilePreview, SaveBar, Section, Switch, icon};

#[component]
fn ActivityCard(activity: crate::protocol::Activity) -> Element {
    rsx! {
        div { class: "mt-3 rounded-xl border border-[var(--edge)] p-3", style: "background-color: var(--bg2); display: flow-root;",
            div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                {crate::i18n::label(activity.kind.verb())}
            }
            div { style: "float: left; width: 48px; height: 48px; margin-right: 10px; border-radius: 8px; overflow: hidden; display: flex; align-items: center; justify-content: center;",
                if let Some(image) = activity.image.as_deref() {
                    img { src: "{image}", alt: "{activity.name}", style: "width: 48px; height: 48px; object-fit: cover;" }
                } else {
                    span { style: "font-size: 28px;", "🎮" }
                }
            }
            div { class: "text-sm text-[var(--text)] font-medium break-words", "{activity.name}" }
            if let Some(details) = activity.details.as_deref() {
                div { class: "text-xs text-[var(--text-muted)] break-words mt-0.5", "{details}" }
            }
            if let Some(st) = activity.state.as_deref() {
                div { class: "text-xs text-[var(--text-muted)] break-words mt-0.5", "{st}" }
            }
            if let Some(start) = activity.started_ms {
                ActivityElapsed { started_ms: start }
            }
        }
    }
}

#[component]
fn ActivityElapsed(started_ms: i64) -> Element {
    let text = elapsed_since(started_ms, chrono::Utc::now().timestamp_millis())
        .map(|e| crate::i18n::text("{0} elapsed", &[e]))
        .unwrap_or_default();
    rsx! { div {
        class: "text-xs text-[var(--text-dim)] font-mono mt-1",
        "data-activity-start": "{started_ms}",
        "data-activity-clock": "",
        "data-activity-suffix": crate::i18n::label("elapsed"),
        "{text}"
    } }
}

#[component]
fn ProfileActivity(pubkey: String) -> Element {
    let state = use_app_state();
    let activity = use_memo(use_reactive((&pubkey,), move |(pubkey,)| {
        state.read().activity_of(&pubkey).cloned()
    }));
    rsx! { if let Some(activity) = activity() { ActivityCard { activity } } }
}

pub use crate::member_list::activity_line;

/// `1:04:12` past the hour mark, `04:12` under it, and nothing at all for a
/// clock that has not started or that claims to start in the future.
pub fn elapsed_since(started_ms: i64, now_ms: i64) -> Option<String> {
    if started_ms <= 0 || now_ms < started_ms {
        return None;
    }
    let total = (now_ms - started_ms) / 1000;
    let (h, m, sec) = (total / 3600, (total % 3600) / 60, total % 60);
    Some(if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    })
}

pub fn status_color(status: &str) -> &'static str {
    match status {
        "away" => "var(--warn)",
        "dnd" => "var(--danger)",
        "offline" => "var(--text-dim)",
        _ => "var(--success)",
    }
}

pub(crate) use crate::image_edit::{embed_image, to_data_url};

pub(crate) use crate::profile_editor::IMAGE_HELP;

pub(crate) fn check_image(bytes: &[u8], mime: &str, max_bytes: usize) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("That file is empty.".into());
    }
    if !mime.starts_with("image/") {
        return Err(format!("That's a {mime} file, not an image. {IMAGE_HELP}"));
    }
    if bytes.len() > max_bytes {
        return Err(format!(
            "That image is {:.1} MB — too big to upload. {IMAGE_HELP}",
            bytes.len() as f64 / 1_000_000.0
        ));
    }
    Ok(())
}

pub(crate) fn image_mime(reported: Option<String>) -> String {
    reported
        .filter(|m| m.starts_with("image/"))
        .unwrap_or_else(|| "image/png".to_string())
}

fn read_profile_image(path: &std::path::Path, limit: usize) -> Result<String, String> {
    use std::io::Read;
    let file = gromi_rt::fs::File::open(path).map_err(|_| "Couldn't read that file.")?;
    let size = file
        .metadata()
        .map_err(|_| "Couldn't read that file.")?
        .len();
    if size > limit as u64 {
        return Err(format!(
            "That image is {:.1} MB — too big to upload. {IMAGE_HELP}",
            size as f64 / 1_000_000.0
        ));
    }
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn't read that file.")?;
    let format = image::guess_format(&bytes).map_err(|_| "That's not a supported image.")?;
    let mime = format.to_mime_type();
    check_image(&bytes, mime, limit)?;
    Ok(to_data_url(&bytes, mime))
}

fn pick_profile_image(
    limit: usize,
    editing: Signal<Option<String>>,
    error: Signal<Option<String>>,
    mut generation: Signal<u64>,
) {
    let request = generation.peek().wrapping_add(1);
    generation.set(request);
    spawn(async move {
        load_profile_image(
            request,
            generation,
            editing,
            error,
            async {
                crate::file_dialog::pick_file(&[(
                    crate::i18n::label("Image"),
                    crate::file_dialog::IMAGE_EXTENSIONS,
                )])
                .await
            },
            move |file| async move {
                gromi_rt::task::spawn_blocking(move || read_profile_image(&file, limit))
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|result| result)
            },
        )
        .await;
    });
}

async fn load_profile_image<T, R: std::future::Future<Output = Result<String, String>>>(
    request: u64,
    generation: Signal<u64>,
    mut editing: Signal<Option<String>>,
    mut error: Signal<Option<String>>,
    pick: impl std::future::Future<Output = Result<Option<T>, String>>,
    read: impl FnOnce(T) -> R,
) {
    if *generation.peek() != request {
        return;
    }
    let picked = pick.await;
    if *generation.peek() != request {
        return;
    }
    let result = match picked {
        Ok(Some(file)) => read(file).await,
        Ok(None) => return,
        Err(message) => Err(message),
    };
    if *generation.peek() != request {
        return;
    }
    match result {
        Ok(image) => {
            error.set(None);
            editing.set(Some(image));
        }
        Err(message) => error.set(Some(message)),
    }
}

fn use_profile_image(
    pubkey: &str,
    banner: bool,
    account: bool,
) -> Memo<Option<crate::image_assets::ImageSource>> {
    let state = use_app_state();
    let pubkey = pubkey.to_owned();
    let live = use_memo(use_reactive(
        (&pubkey, &account),
        move |(pubkey, account)| {
            let s = state.read();
            let address = crate::member_list::picture_address(&s, &pubkey, banner, account)?;
            let resolved = s.media_src(address)?;
            if let Some((owner, pictures)) = &s.account_pictures
                && owner == &pubkey
            {
                let cached = if banner {
                    &pictures.banner
                } else {
                    &pictures.avatar
                };
                if let Some(data) = cached
                    .as_ref()
                    .filter(|data| std::ptr::eq(data.as_str(), address))
                {
                    return Some(crate::image_assets::source(data.clone()));
                }
            }
            let data = match address.strip_prefix("media:") {
                Some(blob) => s
                    .emoji_images
                    .get_shared(blob)
                    .filter(|data| !data.is_empty()),
                None => Some(std::sync::Arc::new(resolved.to_owned())),
            }?;
            Some(crate::image_assets::source(data))
        },
    ));
    let request = use_memo(use_reactive((&pubkey,), move |(pubkey,)| {
        if banner || live().is_some() {
            return None;
        }
        let s = state.read();
        let address = s.avatar_address(&pubkey).map(str::to_owned);
        // An explicit deletion outranks an older disk copy.
        if address.is_none()
            && (s.profiles.contains_key(&pubkey)
                || s.account_pictures
                    .as_ref()
                    .is_some_and(|(owner, _)| owner == &pubkey))
        {
            return None;
        }
        Some((pubkey, address))
    }));
    let cached = use_resource(move || async move {
        let (owner, address) = request()?;
        let key = (owner.clone(), address.clone());
        let root = crate::identity::config_dir();
        let runtime = tokio::runtime::Handle::try_current().ok()?;
        match runtime
            .spawn_blocking(move || crate::avatar_cache::load(&root, &owner, address.as_deref()))
            .await
        {
            Ok(data) => Some((key, data.map(std::sync::Arc::new))),
            Err(error) => {
                tracing::debug!(%error, "could not read cached avatar");
                None
            }
        }
    });
    use_memo(move || {
        live().or_else(|| {
            let key = request()?;
            let value = cached.read();
            let (loaded_key, data) = value.as_ref()?.as_ref()?;
            (loaded_key == &key)
                .then(|| data.clone())
                .flatten()
                .map(crate::image_assets::source)
        })
    })
}

#[component]
fn ProfileBanner(pubkey: String, accent: String) -> Element {
    let image = use_profile_image(&pubkey, true, false);
    rsx! {
        if let Some(b) = image() {
            img { class: "h-24 w-full object-cover block", src: "{b}", alt: crate::i18n::text("banner", &[]) }
        } else {
            div { class: "h-24 w-full", style: "background: linear-gradient(150deg, {accent}, transparent 80%), var(--bg2);" }
        }
    }
}

#[component]
pub fn Avatar(
    #[props(into)] pubkey: String,
    #[props(into)] name: String,
    #[props(into)] size: String,
    #[props(into, default = "text-xs".to_string())] text: String,
    #[props(default)] account: bool,
) -> Element {
    let image = use_profile_image(&pubkey, false, account);
    let avatar = image();

    rsx! {
        div {
            class: "dxf-avatar rounded-md border border-[var(--border)] overflow-hidden shrink-0 flex items-center justify-center text-[var(--accent-strong)] font-medium {size} {text}",
            if let Some(url) = avatar {
                img { class: "w-full h-full object-cover", src: "{url}", alt: "{name}", draggable: false }
            } else {
                span { class: "dxf-gnome", dangerous_inner_html: crate::gnome_avatar::svg(&pubkey) }
            }
        }
    }
}

#[component]
pub fn ProfileCard(
    #[props(default)] embedded: bool,
    #[props(default)] peer: Option<String>,
) -> Element {
    let mut state = use_app_state();
    let nostr = use_context::<crate::nostr::service::NostrTx>();
    crate::features::bot_commands::use_command_sent();
    let command_form = use_memo(move || state.read().command_form.clone());

    let profile = use_memo(move || {
        let snapshot = state.read();
        let pubkey = peer.clone().or_else(|| snapshot.profile_card.clone())?;
        let facts = crate::member_list::card_facts(&snapshot, pubkey, embedded);
        Some((
            facts.pubkey,
            facts.name,
            facts.bio,
            facts.status,
            facts.custom_status,
            facts.global,
            facts.is_self,
            facts.is_contact,
            facts.progress,
            facts.roles,
        ))
    });
    let Some((
        pubkey,
        name,
        bio,
        status,
        custom_status,
        global,
        is_self,
        is_contact,
        progress,
        member_roles,
    )) = profile()
    else {
        return rsx! { Fragment {} };
    };
    let disc = discriminator(&pubkey);
    let dm_pubkey = pubkey.clone();
    let contact_pubkey = pubkey.clone();
    let nostr_contact = nostr.clone();
    let signature = crate::identity::color_signature(&pubkey, 15);
    let accent = crate::identity::signature_accent(&pubkey);
    let xp_pct = progress.pct;
    let xp_count = match progress.target {
        Some(target) => {
            crate::i18n::text("{0}/{1} XP", &[progress.xp.to_string(), target.to_string()])
        }
        None => crate::i18n::text("{0} XP", &[progress.xp.to_string()]),
    };
    let xp_next = match (progress.target, progress.next.clone()) {
        (Some(target), Some(next)) => {
            crate::i18n::text("{0} XP to {1}", &[(target - progress.xp).to_string(), next])
        }
        _ => crate::i18n::text("Highest rank", &[]),
    };
    let npub = crate::identity::npub_of(&pubkey);
    let copy_npub = npub.clone();
    // A bot's command form takes the card's place; back returns to it (#629's design).
    let form = command_form().filter(|f| !embedded && f.bot_pubkey == pubkey);

    rsx! {
        div {
            class: if embedded { "panel-hover w-full h-full min-w-0 flex flex-col bg-[var(--panel)] border border-[var(--border)] rounded-xl overflow-hidden" } else { "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50" },
            onclick: move |_| {
                if !embedded {
                    let mut s = state.write();
                    s.profile_card = None;
                    s.command_form = None;
                }
            },
            if embedded {
                div { class: "h-12 px-3.5 shrink-0 flex items-center border-b border-[var(--border)] font-semibold text-sm",
                    {crate::i18n::text("Profile", &[])}
                }
            }
            div {
                class: if embedded { "dxf-dm-profile dxf-no-drag w-full min-w-0 flex-1 min-h-0 overflow-y-auto bg-[var(--panel2)]" } else if form.is_some() { "dxf-modal-in w-[24rem] max-w-full h-[min(40rem,88vh)] flex flex-col bg-[var(--panel2)] border border-[var(--edge)] rounded-2xl shadow-2xl overflow-hidden" } else { "dxf-modal-in w-[24rem] max-w-full max-h-[88vh] overflow-y-auto bg-[var(--panel2)] border border-[var(--edge)] rounded-2xl shadow-2xl" },
                onclick: move |e| e.stop_propagation(),
                for f in form.clone().into_iter() {
                    crate::features::bot_commands::CommandView { key: "{f.bot_pubkey}/{f.command}", form: f }
                }
                if form.is_none() {
                ProfileBanner { pubkey: pubkey.clone(), accent: accent.clone() }
                div { class: "px-5 pb-5 -mt-10", style: "min-width: 0; overflow-wrap: anywhere;",
                    div { class: "inline-block rounded-2xl p-1", style: "background: var(--panel2);",
                        Avatar {
                            pubkey: pubkey.clone(),
                            name: name.clone(),
                            size: "w-20 h-20 rounded-xl",
                            text: "text-2xl",
                        }
                    }
                    div { class: "mt-3 flex items-center gap-2 flex-wrap",
                        span { class: "w-2.5 h-2.5 rounded-full shrink-0", style: "background-color:{status_color(&status)};", title: crate::i18n::message(&(status).to_string()) }
                        span { class: "dxf-display text-2xl font-bold", style: "color: {accent};",
                            "{name}"
                        }
                        span { class: "text-[var(--text-dim)] font-mono text-sm", "#{disc}" }
                        span { class: "flex items-center gap-1 px-2 py-0.5 rounded-md text-xs",
                            style: "background: color-mix(in srgb, var(--up) 12%, transparent); color: var(--up);",
                            {crate::i18n::text("✓ Key verified", &[])}
                        }
                    }
                    if let Some(cs) = custom_status {
                        div { class: "mt-1 text-sm text-[var(--text-muted)] italic", "{cs}" }
                    }
                    // For a bot, what it does comes first.
                    if !embedded { crate::features::bot_commands::BotCommandsSection { bot_pubkey: pubkey.clone() } }
                    ProfileActivity { pubkey: pubkey.clone() }
                    div { class: "mt-3 rounded-xl border border-[var(--edge)] p-3", style: "background: var(--bg2);",
                        div { class: "flex items-center justify-between mb-1.5",
                            span { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]", {crate::i18n::text("Nostr public key", &[])} }
                            button {
                                class: "text-[10px] uppercase tracking-wider text-[var(--accent-strong)] border border-[var(--edge)] rounded-md px-2 py-0.5 hover:border-[var(--accent)] transition-colors",
                                onclick: move |_| {
                                    crate::clipboard::copy_text(&copy_npub);
                                },
                                {crate::i18n::text("Copy", &[])}
                            }
                        }
                        div { class: "font-mono text-xs text-[var(--text-muted)] break-all leading-relaxed", "{npub}" }
                        div { class: "flex gap-1 mt-2.5",
                            for c in signature.iter() {
                                div { class: "h-2 flex-1 rounded-full", style: "background-color: {c};" }
                            }
                        }
                    }
                    if let Some(bio) = bio {
                        div { class: "mt-3 text-sm text-[var(--text-muted)] whitespace-pre-wrap break-words", "{bio}" }
                    }
                    if !member_roles.is_empty() {
                        div { class: "mt-3",
                            div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5", {crate::i18n::text("Roles", &[])} }
                            div { class: "flex flex-wrap gap-1.5",
                                for role in member_roles.iter() {
                                    {
                                        let color = role.color.clone()
                                            .filter(|c| !c.trim().is_empty())
                                            .unwrap_or_else(|| "var(--text-muted)".into());
                                        rsx! {
                                            span {
                                                key: "{role.id}",
                                                class: "flex items-center gap-1.5 px-2 py-0.5 rounded-md border text-xs",
                                                style: "color: {color}; border-color: color-mix(in srgb, {color} 45%, transparent); background: color-mix(in srgb, {color} 10%, transparent);",
                                                span { class: "w-2 h-2 rounded-full shrink-0", style: "background-color: {color};" }
                                                "{role.name}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !embedded {
                    div { class: "mt-4 flex items-center gap-3",
                        title: crate::i18n::text("Earned on this server, counted by it", &[]),
                        span {
                            class: "dxf-display text-sm font-bold shrink-0",
                            style: match progress.color.clone() {
                                Some(c) => format!("color: {c};"),
                                None => "color: var(--accent-strong);".to_string(),
                            },
                            "{progress.label}"
                        }
                        div { class: "flex-1 h-2 rounded-full overflow-hidden", style: "background-color: var(--bg2);",
                            div { class: "h-full rounded-full", style: "width: {xp_pct}%; background-image: linear-gradient(90deg, #8fb0ff, var(--accent));" }
                        }
                        span { class: "text-[10px] text-[var(--text-dim)] shrink-0", "{xp_count}" }
                    }
                    div { class: "mt-1 text-right text-[10px] text-[var(--text-dim)]", "{xp_next}" }
                    }
                    // Deliberately quiet, and deliberately labelled: this number
                    // is signed by the person it flatters and by nobody else.
                    if let Some(g) = global {
                        div { class: "mt-1.5 flex items-center gap-2",
                            span { class: "text-[10px] text-[var(--text-muted)] shrink-0",
                                {crate::i18n::text("Across servers: {0}", &[crate::features::leveling::global_label(g)])}
                            }
                            span {
                                class: "text-[9px] px-1.5 py-px rounded bg-white/[0.04] text-[var(--text-dim)] uppercase tracking-wider shrink-0",
                                title: crate::i18n::text("Published by this key to Nostr and checked by nobody. It gates nothing.", &[]),
                                {crate::i18n::text("self-reported", &[])}
                            }
                        }
                    }
                    if !is_self {
                        button {
                            class: "dxf-btn-quiet mt-4 w-full",
                            title: if is_contact { crate::i18n::text("Remove from your Nostr contact list. This list is public.", &[]) } else { crate::i18n::text("Add to your Nostr contact list, so they follow you to any server. This list is public.", &[]) },
                            onclick: move |_| {
                                nostr_contact.send(crate::nostr::service::NostrCmd::SetContact {
                                    peer: contact_pubkey.clone(),
                                    keep: !is_contact,
                                });
                            },
                            if is_contact { {crate::i18n::text("✓ In your contacts", &[])} } else { {crate::i18n::text("+ Add contact", &[])} }
                        }
                        if !embedded { button {
                            class: "dxf-cta dxf-btn-lg mt-2 w-full",
                            onclick: move |_| {
                                nostr.send(crate::nostr::service::NostrCmd::Open {
                                    peer: dm_pubkey.clone(),
                                });
                                state.write().profile_card = None;
                            },
                            {crate::i18n::text("Message", &[])}
                        } }
                    }
                }
                }
            }
        }
    }
}

const DIALOG: &str = "dxf-profile-editor";
const NAME_INPUT: &str = "dxf-pe-name-input";
const CUSTOM_INPUT: &str = "dxf-pe-custom";

/// A picture as the editor draws it: the draft's, or the gnome everyone gets by default.
#[component]
fn Face(pubkey: String, src: Option<String>) -> Element {
    rsx! {
        span { class: "dxf-pe-face",
            if let Some(src) = src {
                img { src: "{src}", alt: "", draggable: false }
            } else {
                span { class: "dxf-gnome", dangerous_inner_html: crate::gnome_avatar::svg(&pubkey) }
            }
        }
    }
}

/// `background-image` alone, never the shorthand: the value changes while open (trap 31).
fn banner_style(src: Option<&str>, accent: &str) -> String {
    match src {
        Some(src) => format!("background-image: url(\"{src}\");"),
        None => format!(
            "background-image: linear-gradient(150deg, {accent}, transparent 80%); background-color: var(--bg2);"
        ),
    }
}

#[component]
/// The trigger is whatever the caller puts inside: the account row is the one
/// place your own name, face and key are already on screen, so it opens itself
/// rather than growing an icon beside it.
pub fn ProfileEditor(
    class: String,
    #[props(default)] request: Option<Signal<u64>>,
    children: Element,
) -> Element {
    let identity = use_context::<crate::identity::Identity>();
    let identity_name = identity.display_name.clone();
    let rename = try_use_context::<super::account::RenameAccount>();
    let renames = rename.is_some();
    let profile_owner = use_signal(|| identity.pubkey);
    let state = use_app_state();
    let gateway = use_gateway();
    let nostr = use_context::<crate::nostr::service::NostrTx>();

    let mut open = use_signal(|| false);
    let mut display_name = use_signal(String::new);
    let mut original_name = use_signal(String::new);
    let mut avatar = use_signal::<Option<String>>(|| None);
    let mut banner = use_signal::<Option<String>>(|| None);
    let mut bio = use_signal(String::new);
    let mut status = use_signal(|| "online".to_string());
    let mut custom_status = use_signal(String::new);
    let mut show_crown = use_signal(|| true);
    let mut show_operator = use_signal(|| true);
    let mut saved = use_signal(crate::profile_editor::Draft::default);
    let mut err = use_signal::<Option<String>>(|| None);
    let mut editing_avatar = use_signal(|| None::<String>);
    let mut editing_banner = use_signal(|| None::<String>);
    let mut image_generation = use_signal(|| 0_u64);
    let mut asking_discard = use_signal(|| false);
    let mut reset_images = move || {
        image_generation.with_mut(|n| *n = n.wrapping_add(1));
        editing_avatar.set(None);
        editing_banner.set(None);
    };
    let draft = move || crate::profile_editor::Draft {
        name: display_name(),
        avatar: avatar(),
        banner: banner(),
        bio: bio(),
        status: status(),
        custom_status: custom_status(),
        show_crown: show_crown(),
        show_operator: show_operator(),
    };
    let dirty = use_memo(move || crate::profile_editor::has_changes(&saved(), &draft(), renames));
    let close = use_callback(move |()| {
        reset_images();
        asking_discard.set(false);
        open.set(false);
    });
    let try_close = use_callback(move |()| {
        if *dirty.peek() {
            asking_discard.set(true);
        } else {
            close.call(());
        }
    });

    let load_current = use_callback(move |()| {
        reset_images();
        let owner = profile_owner.peek().clone();
        let s = state.read();
        let name = s.display_name_or(&owner, &identity_name);
        display_name.set(name.clone());
        original_name.set(name.clone());
        let fields = crate::profile_editor::saved_fields(&s, || crate::profile::load(&owner))
            .unwrap_or_default();
        avatar.set(fields.avatar.clone());
        banner.set(fields.banner.clone());
        bio.set(fields.bio.clone());
        status.set(fields.status.clone());
        custom_status.set(fields.custom_status.clone());
        show_crown.set(fields.show_crown);
        show_operator.set(fields.show_operator);
        saved.set(crate::profile_editor::Draft { name, ..fields });
    });
    let mut show = move || {
        load_current(());
        err.set(None);
        asking_discard.set(false);
        open.set(true);
    };

    let mut save = move || {
        let mut original = original_name.peek().clone();
        let result = crate::profile_editor::save(
            state,
            &nostr,
            &gateway,
            &profile_owner.peek(),
            &draft(),
            &mut original,
            rename.map(|rename| move |name| rename.0.call(name)),
        );
        if *original_name.peek() != original {
            original_name.set(original);
        }
        match result {
            Ok(true) => close.call(()),
            Ok(false) => {}
            Err(message) => err.set(Some(message)),
        }
    };

    let mut seen = use_signal(|| 0_u64);
    use_effect(move || {
        let Some(asked) = request.map(|r| r()) else {
            return;
        };
        if asked > *seen.peek() {
            seen.set(asked);
            // Opened from a task so the effect tracks only the request, not what loading reads.
            spawn(async move { show() });
        }
    });
    let mut was_open = use_signal(|| false);
    use_effect(move || {
        let now = open();
        if now == *was_open.peek() {
            return;
        }
        was_open.set(now);
        if now {
            super::focus::remember_opener();
            let first = serde_json::to_string(NAME_INPUT).unwrap_or_default();
            let dialog = serde_json::to_string(DIALOG).unwrap_or_default();
            document::eval(&format!(
                "requestAnimationFrame(()=>{{const e=document.getElementById({first})||document.querySelector('#'+{dialog}+' button');if(e)e.focus();}});"
            ));
        } else {
            super::focus::restore_opener();
        }
    });

    let pubkey = profile_owner.read().clone();
    let (owns_a_guild, is_operator) = crate::profile_editor::visibility(&state.read());
    let resolve = |address: Option<String>| {
        address.and_then(|a| state.read().media_src(&a).map(str::to_string))
    };
    let face = resolve(avatar());
    let banner_src = resolve(banner());
    let accent = crate::identity::signature_accent(&pubkey);
    let shown_name = if renames {
        display_name()
    } else {
        state
            .read()
            .display_name_or(&pubkey, &identity.display_name)
    };

    rsx! {
        button {
            class: "{class}",
            title: crate::i18n::text("Edit your profile", &[]),
            aria_label: crate::i18n::text("Edit your profile", &[]),
            onclick: move |_| show(),
            {children}
        }

        if let Some(src) = editing_avatar() {
            crate::features::image_editor::ImageEditor {
                src,
                shape: crate::features::image_editor::CropShape::Square,
                on_cancel: move |_| reset_images(),
                on_apply: move |cropped: String| {
                    editing_avatar.set(None);
                    let (val, note) = embed_image(cropped);
                    err.set(note);
                    avatar.set(val);
                },
            }
        }
        if let Some(src) = editing_banner() {
            crate::features::image_editor::ImageEditor {
                src,
                shape: crate::features::image_editor::CropShape::Banner,
                on_cancel: move |_| reset_images(),
                on_apply: move |cropped: String| {
                    editing_banner.set(None);
                    let (val, note) = embed_image(cropped);
                    err.set(note);
                    banner.set(val);
                },
            }
        }
        if open() {
            div {
                class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
                onclick: move |_| try_close.call(()),
                super::form_kit::KitStyle {}
                style { {include_str!("../../assets/profile_editor.css")} }
                div {
                    id: DIALOG,
                    class: "dxf-sheet dxf-modal-in dxf-kit-dialog dxf-pe-dialog",
                    role: "dialog",
                    aria_modal: "true",
                    aria_labelledby: "dxf-pe-title",
                    "data-dxf-steady": "true",
                    onclick: move |e| e.stop_propagation(),
                    onkeydown: move |e| {
                        if super::focus::trap(&e, DIALOG) {
                            try_close.call(());
                        }
                    },
                    DialogHead {
                        title_id: "dxf-pe-title",
                        title: crate::i18n::text("Edit profile", &[]),
                        sub: crate::i18n::text("How you look on every server and in DMs", &[]),
                        picture: rsx! { Avatar { pubkey: pubkey.clone(), name: shown_name.clone(), size: "w-10 h-10 rounded-xl", account: true } },
                        on_close: move |_| try_close.call(()),
                    }
                    div { class: "dxf-kit-editor",
                        div { class: "dxf-kit-cols",
                            div { class: "dxf-kit-form",
                                div { class: "dxf-pe-identity",
                                    div { class: "dxf-pe-banner", style: banner_style(banner_src.as_deref(), &accent),
                                        button {
                                            r#type: "button",
                                            class: "dxf-pe-on-banner",
                                            onclick: move |_| pick_profile_image(crate::image_edit::MAX_BANNER_INPUT_BYTES, editing_banner, err, image_generation),
                                            {icon(super::icons::IMAGE)}
                                            {crate::i18n::text("Change banner", &[])}
                                        }
                                        if banner().is_some() {
                                            button {
                                                r#type: "button",
                                                class: "dxf-pe-on-banner dxf-pe-round",
                                                aria_label: crate::i18n::text("Remove banner", &[]),
                                                title: crate::i18n::text("Remove banner", &[]),
                                                onclick: move |_| { reset_images(); banner.set(None); },
                                                {icon(super::icons::TRASH)}
                                            }
                                        }
                                    }
                                    div { class: "dxf-pe-who",
                                        div { class: "dxf-pe-portrait",
                                            Face { pubkey: pubkey.clone(), src: face.clone() }
                                            button {
                                                r#type: "button",
                                                class: "dxf-pe-camera",
                                                aria_label: crate::i18n::text("Change picture", &[]),
                                                title: crate::i18n::text("Change picture", &[]),
                                                onclick: move |_| pick_profile_image(crate::image_edit::MAX_AVATAR_INPUT_BYTES, editing_avatar, err, image_generation),
                                                {icon(super::icons::CAMERA)}
                                            }
                                        }
                                        div { class: "dxf-pe-fields",
                                            if renames {
                                                label { class: "dxf-kit-label", r#for: NAME_INPUT, {crate::i18n::text("Display name", &[])} }
                                                input {
                                                    id: NAME_INPUT,
                                                    class: "dxf-input",
                                                    r#type: "text",
                                                    aria_label: crate::i18n::text("Display name", &[]),
                                                    maxlength: crate::protocol::MAX_USERNAME_LEN as i64,
                                                    value: "{display_name}",
                                                    oninput: move |e| display_name.set(crate::protocol::truncate_username(&e.value())),
                                                }
                                                p { class: "dxf-kit-help", {crate::i18n::text("This changes your account name across Gromi.", &[])} }
                                            } else {
                                                span { class: "dxf-kit-display dxf-pe-name", "{shown_name}" }
                                            }
                                            if avatar().is_some() {
                                                button {
                                                    r#type: "button",
                                                    class: "dxf-kit-link",
                                                    onclick: move |_| { reset_images(); avatar.set(None); },
                                                    {crate::i18n::text("Remove picture", &[])}
                                                }
                                            }
                                        }
                                    }
                                    p { class: "dxf-kit-help dxf-pe-limits", {crate::i18n::label(IMAGE_HELP)} }
                                }

                                Section {
                                    icon_svg: super::icons::CHECK_CIRCLE,
                                    title: crate::i18n::text("Status", &[]),
                                    sub: crate::i18n::text("Shown next to your name", &[]),
                                    fieldset { class: "dxf-pe-statuses",
                                        legend { class: "dxf-kit-sr", {crate::i18n::text("Status", &[])} }
                                        for (id, label) in crate::profile_editor::STATUSES {
                                            label { key: "{id}", class: "dxf-pe-status",
                                                input {
                                                    r#type: "radio",
                                                    name: "dxf-pe-status",
                                                    value: id,
                                                    checked: status() == id,
                                                    onchange: move |_| status.set(id.to_string()),
                                                }
                                                span { class: "dxf-pe-dot", style: "background-color: {status_color(id)};" }
                                                {crate::i18n::label(label)}
                                            }
                                        }
                                    }
                                    CustomStatusField { value: custom_status }
                                }

                                Section {
                                    icon_svg: super::icons::TYPE,
                                    title: crate::i18n::text("About you", &[]),
                                    sub: crate::i18n::text("Your bio, on your profile card", &[]),
                                    div { class: "dxf-kit-field",
                                        label { class: "dxf-kit-label", r#for: "dxf-pe-bio",
                                            {crate::i18n::text("Bio", &[])}
                                            small { {crate::i18n::text("optional", &[])} }
                                        }
                                        textarea {
                                            id: "dxf-pe-bio",
                                            class: "dxf-input",
                                            rows: 4,
                                            maxlength: 280,
                                            value: "{bio}",
                                            oninput: move |e| bio.set(e.value()),
                                        }
                                        span { class: "dxf-pe-count", "{bio.read().chars().count()}/280" }
                                    }
                                }

                                if owns_a_guild || is_operator {
                                    Section {
                                        icon_svg: super::icons::AWARD,
                                        title: crate::i18n::text("Badges", &[]),
                                        sub: match (owns_a_guild, is_operator) {
                                            (true, true) => crate::i18n::text("Only shown because you own a guild and run this server", &[]),
                                            (true, false) => crate::i18n::text("Only shown because you own a guild", &[]),
                                            _ => crate::i18n::text("Only shown because you run this server", &[]),
                                        },
                                        if owns_a_guild {
                                            Switch {
                                                icon_svg: Some(super::icons::CROWN),
                                                label: crate::i18n::text("Crown on guilds I own", &[]),
                                                help: crate::i18n::text("Next to your name in guilds you created", &[]),
                                                on: show_crown(),
                                                onchange: move |on: bool| show_crown.set(on),
                                            }
                                        }
                                        if is_operator {
                                            Switch {
                                                icon_svg: Some(super::icons::SCREEN),
                                                label: crate::i18n::text("I run this server", &[]),
                                                help: crate::i18n::text("A small server icon next to your name here", &[]),
                                                on: show_operator(),
                                                onchange: move |on: bool| show_operator.set(on),
                                            }
                                        }
                                    }
                                }

                                SavedEmojiSection {}
                                DmFilesSection {}
                            }
                            ProfileEditorPreview {
                                pubkey: pubkey.clone(),
                                name: shown_name.clone(),
                                face: face.clone(),
                                banner: banner_style(banner_src.as_deref(), &accent),
                                accent: accent.clone(),
                                status: status(),
                                custom_status: custom_status(),
                                bio: bio(),
                                show_crown: show_crown(),
                                show_operator: show_operator(),
                            }
                        }
                        SaveBar {
                            hint: Some(if dirty() {
                                crate::i18n::text("Unsaved changes", &[])
                            } else {
                                crate::i18n::text("Published to Nostr when you save, so it follows you everywhere", &[])
                            }),
                            error: err().map(|e| crate::i18n::message(&e)),
                            save_label: crate::i18n::text("Save", &[]),
                            save_disabled: !dirty() || (renames && display_name.read().trim().is_empty()),
                            on_cancel: move |_| try_close.call(()),
                            on_save: move |_| save(),
                        }
                    }
                    if asking_discard() {
                        super::form_kit::DiscardPrompt {
                            on_keep: move |_| asking_discard.set(false),
                            on_discard: move |_| close.call(()),
                        }
                    }
                }
            }
        }
    }
}

/// The custom status, with a button that puts an emoji where the cursor was.
#[component]
fn CustomStatusField(value: Signal<String>) -> Element {
    let mut value = value;
    let mut picking = use_signal(|| false);
    let insert = move |glyph: String| {
        picking.set(false);
        let id = serde_json::to_string(CUSTOM_INPUT).unwrap_or_default();
        let glyph = serde_json::to_string(&glyph).unwrap_or_default();
        spawn(async move {
            let mut asked = document::eval(&format!(
                "const e=document.getElementById({id});if(!e)return null;const v=e.value,s=e.selectionStart??v.length,t=e.selectionEnd??s,g={glyph};requestAnimationFrame(()=>{{e.focus();e.setSelectionRange(s+g.length,s+g.length);}});return v.slice(0,s)+g+v.slice(t);"
            ));
            if let Ok(Some(next)) = asked.recv::<Option<String>>().await {
                value.set(next.chars().take(80).collect());
            }
        });
    };
    rsx! {
        div { class: "dxf-kit-field",
            label { class: "dxf-kit-label", r#for: CUSTOM_INPUT,
                {crate::i18n::text("Custom status", &[])}
                small { {crate::i18n::text("optional", &[])} }
            }
            div { class: "dxf-pe-with-button",
                input {
                    id: CUSTOM_INPUT,
                    class: "dxf-input",
                    r#type: "text",
                    maxlength: 80,
                    value: "{value}",
                    oninput: move |e| value.set(e.value()),
                }
                button {
                    r#type: "button",
                    class: "dxf-pe-emoji-btn",
                    aria_label: crate::i18n::text("Add an emoji", &[]),
                    aria_expanded: "{picking()}",
                    onclick: move |_| picking.toggle(),
                    {icon(super::icons::SMILE)}
                }
                if picking() {
                    div {
                        class: "dxf-pe-emoji-pop",
                        onkeydown: move |e| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                picking.set(false);
                            }
                        },
                        super::chat::GlyphPicker {
                            on_pick: insert,
                            on_escape: move |_| picking.set(false),
                        }
                    }
                }
            }
        }
    }
}

/// "How others see you": the card fed by the draft, in the open guild or in DMs.
#[component]
fn ProfileEditorPreview(
    pubkey: String,
    name: String,
    face: Option<String>,
    banner: String,
    accent: String,
    status: String,
    custom_status: String,
    bio: String,
    show_crown: bool,
    show_operator: bool,
) -> Element {
    let state = use_app_state();
    let guild = {
        let s = state.read();
        s.selected_guild
            .and_then(|id| s.guilds.iter().find(|g| g.id == id))
            .map(|g| (g.id, g.name.clone(), g.owner_pubkey == pubkey))
    };
    let mut in_guild = use_signal(|| true);
    let guild_view = guild.is_some() && in_guild();
    let facts =
        guild_view.then(|| crate::member_list::card_facts(&state.read(), pubkey.clone(), false));
    let is_operator = state.read().is_operator;
    let crown = guild_view && show_crown && guild.as_ref().is_some_and(|g| g.2);
    let operator = guild_view && show_operator && is_operator;
    let status_label = crate::profile_editor::STATUSES
        .iter()
        .find(|(id, _)| *id == status)
        .map(|(_, label)| crate::i18n::label(label))
        .unwrap_or_default();
    let presence = match custom_status.trim() {
        "" => status_label.to_string(),
        custom => format!("{status_label} · {custom}"),
    };
    let npub = crate::identity::npub_of(&pubkey);
    let short_npub = match (
        npub.get(..12),
        npub.len().checked_sub(4).and_then(|i| npub.get(i..)),
    ) {
        (Some(head), Some(tail)) if npub.len() > 20 => format!("{head}…{tail}"),
        _ => npub.clone(),
    };
    rsx! {
        aside { class: "dxf-kit-aside", aria_label: crate::i18n::text("Preview", &[]),
            span { class: "dxf-kit-overline", {crate::i18n::text("How others see you", &[])} }
            if let Some((_, guild_name, _)) = guild.clone() {
                div { class: "dxf-pe-context", role: "group", aria_label: crate::i18n::text("Where the card is seen", &[]),
                    button {
                        r#type: "button",
                        aria_pressed: "{in_guild()}",
                        title: "{guild_name}",
                        onclick: move |_| in_guild.set(true),
                        {crate::i18n::text("In {0}", std::slice::from_ref(&guild_name))}
                    }
                    button {
                        r#type: "button",
                        aria_pressed: "{!in_guild()}",
                        onclick: move |_| in_guild.set(false),
                        {crate::i18n::text("In DMs", &[])}
                    }
                }
            }
            div { class: "dxf-pe-preview",
                ProfilePreview {
                    banner_style: banner,
                    picture: rsx! { Face { pubkey: pubkey.clone(), src: face } },
                    name: if name.trim().is_empty() { crate::i18n::text("Your name", &[]) } else { name.trim().to_string() },
                    name_style: Some(format!("color: {accent};")),
                    badges: rsx! {
                        span { class: "dxf-pe-disc", "#{discriminator(&pubkey)}" }
                        if crown {
                            span { class: "dxf-pe-badge", title: crate::i18n::text("Guild owner", &[]), {icon(super::icons::CROWN)} }
                        }
                        if operator {
                            span { class: "dxf-pe-badge", title: crate::i18n::text("Runs this server", &[]), {icon(super::icons::SCREEN)} }
                        }
                    },
                    div { class: "dxf-pe-presence",
                        span { class: "dxf-pe-dot", style: "background-color: {status_color(&status)};" }
                        "{presence}"
                    }
                    if !bio.trim().is_empty() {
                        p { class: "dxf-kit-bio", "{bio.trim()}" }
                    }
                    if let Some(facts) = facts {
                        if !facts.roles.is_empty() {
                            div { class: "dxf-pe-roles",
                                span { class: "dxf-kit-overline", {crate::i18n::text("Roles", &[])} }
                                div { class: "dxf-pe-role-list",
                                    for role in facts.roles.iter() {
                                        {
                                            let color = role.color.clone()
                                                .filter(|c| !c.trim().is_empty())
                                                .unwrap_or_else(|| "var(--text-muted)".into());
                                            rsx! {
                                                span { key: "{role.id}", class: "dxf-pe-role", style: "border-color: {color};",
                                                    span { class: "dxf-pe-dot", style: "background-color: {color};" }
                                                    "{role.name}"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "dxf-pe-rank",
                            strong { "{facts.progress.label}" }
                            span { class: "dxf-pe-meter", span { style: "width: {facts.progress.pct}%;" } }
                            span {
                                {match facts.progress.target {
                                    Some(target) => crate::i18n::text("{0}/{1} XP", &[facts.progress.xp.to_string(), target.to_string()]),
                                    None => crate::i18n::text("{0} XP", &[facts.progress.xp.to_string()]),
                                }}
                            }
                        }
                    }
                    span { class: "dxf-pe-npub", "{short_npub}" }
                }
            }
            p { class: "dxf-kit-help",
                if guild_view {
                    {crate::i18n::text("Roles, rank and the crown only show inside a guild.", &[])}
                } else {
                    {crate::i18n::text("In DMs people see your name, picture, status and bio. No roles or badges.", &[])}
                }
            }
        }
    }
}

/// Applies at once rather than on Save, like the picker's right-click that
/// fills it: neither is part of the profile anyone else receives.
#[component]
fn SavedEmojiSection() -> Element {
    let mut state = use_app_state();
    crate::features::chat::use_saved_emoji_pictures();
    let saved_emoji: Vec<(crate::settings::SavedEmoji, String)> = {
        let s = state.read();
        s.saved_emoji
            .iter()
            .map(|e| {
                let url = s.emoji_images.get(&e.image).cloned().unwrap_or_default();
                (e.clone(), url)
            })
            .collect()
    };
    let tip = crate::i18n::text(
        "Right-click a guild's emoji in a picker to keep it here. Saved emoji work in DMs.",
        &[],
    );
    let title = if saved_emoji.is_empty() {
        crate::i18n::text("Saved emoji", &[])
    } else {
        crate::i18n::text("Saved emoji · {0}", &[saved_emoji.len().to_string()])
    };
    rsx! {
        Section {
            icon_svg: super::icons::SMILE,
            title,
            sub: crate::i18n::text("Yours to use anywhere", &[]),
            div { class: "dxf-pe-tiles",
                for (e, url) in saved_emoji.iter().cloned() {
                    {
                        let image = e.image.clone();
                        let name = format!(":{}:", e.shortcode);
                        rsx! {
                            div {
                                key: "{e.image}",
                                class: "dxf-pe-tile",
                                title: "{name} — {e.guild_name}",
                                if url.is_empty() {
                                    span { class: "dxf-pe-count", "…" }
                                } else {
                                    img { src: "{url}", alt: "{name}" }
                                }
                                button {
                                    r#type: "button",
                                    class: "dxf-pe-tile-x",
                                    title: crate::i18n::text("Remove from my emoji", &[]),
                                    aria_label: crate::i18n::text("Remove {0} from my emoji", std::slice::from_ref(&name)),
                                    onclick: move |_| state.write().remove_saved_emoji(&image),
                                    {icon(super::icons::CLOSE)}
                                }
                            }
                        }
                    }
                }
                div { class: "dxf-pe-tile dxf-pe-tile-add", role: "img", aria_label: "{tip}", title: "{tip}",
                    {icon(super::icons::PLUS)}
                }
            }
            p { class: "dxf-kit-help", "{tip}" }
        }
    }
}

/// Both DM file servers: two rows with today's choice while folded, both pickers open.
#[component]
fn DmFilesSection() -> Element {
    let settings = use_context::<Signal<crate::settings::ClientSettings>>();
    let mut unfolded = use_signal(|| false);
    let host = |url: &Option<String>| match url {
        Some(url) => crate::features::connect::blob_host(url).to_string(),
        None => crate::i18n::text("Off", &[]),
    };
    let emoji = host(&settings.read().emoji_blob_server);
    let images = host(&settings.read().dm_blob_server);
    let rows = [
        (
            super::icons::SMILE,
            crate::i18n::text("Saved emoji in DMs", &[]),
            emoji,
        ),
        (
            super::icons::IMAGE,
            crate::i18n::text("Encrypted images in DMs", &[]),
            images,
        ),
    ];
    rsx! {
        Section {
            icon_svg: super::icons::PAPERCLIP,
            title: crate::i18n::text("Files in direct messages", &[]),
            sub: crate::i18n::text("Where pictures you send in DMs are stored", &[]),
            div { class: "dxf-pe-files",
                if unfolded() {
                    div { class: "dxf-pe-file",
                        div { class: "dxf-pe-file-head",
                            span { class: "dxf-pe-fold-icon", {icon(rows[0].0)} }
                            strong { class: "dxf-kit-label", "{rows[0].1}" }
                        }
                        crate::features::connect::BlobServerControls { kit: true }
                    }
                    div { class: "dxf-pe-file",
                        div { class: "dxf-pe-file-head",
                            span { class: "dxf-pe-fold-icon", {icon(rows[1].0)} }
                            strong { class: "dxf-kit-label", "{rows[1].1}" }
                        }
                        super::dm_images::FileServerControls { kit: true }
                    }
                } else {
                    for (svg, label, value) in rows {
                        button {
                            key: "{label}",
                            r#type: "button",
                            class: "dxf-pe-fold",
                            aria_expanded: "false",
                            onclick: move |_| unfolded.set(true),
                            span { class: "dxf-pe-fold-icon", {icon(svg)} }
                            span { class: "dxf-pe-fold-text",
                                span { "{label}" }
                                span { class: "dxf-kit-mono", "{value}" }
                            }
                            {icon(super::icons::CHEVRON_RIGHT)}
                        }
                    }
                }
            }
            if unfolded() {
                button {
                    r#type: "button",
                    class: "dxf-kit-disclose",
                    aria_expanded: "true",
                    onclick: move |_| unfolded.set(false),
                    {icon(super::icons::CHEVRON_RIGHT)}
                    {crate::i18n::text("Hide these settings", &[])}
                }
            }
        }
    }
}

#[cfg(test)]
mod profile_name_tests {
    use super::*;
    use crate::render_check::Checked;
    use dioxus::core::{AttributeValue, ElementId, Mutation};
    use std::{any::Any, cell::RefCell, rc::Rc};

    fn labeled(edits: &[Mutation], label: &str) -> ElementId {
        let label = crate::i18n::text(label, &[]);
        edits
            .iter()
            .find_map(|edit| match edit {
                Mutation::SetAttribute {
                    name: "aria-label",
                    value: AttributeValue::Text(value),
                    id,
                    ..
                } if *value == label => Some(*id),
                _ => None,
            })
            .unwrap()
    }

    fn click(dom: &VirtualDom, id: ElementId) {
        let data: Rc<dyn Any> = Rc::new(dioxus::html::PlatformEventData::new(Box::new(
            dioxus::html::SerializedMouseData::default(),
        )));
        dom.runtime()
            .handle_event("click", Event::new(data, true), id);
    }

    fn input(dom: &VirtualDom, id: ElementId, value: &str) {
        let data: dioxus::html::SerializedFormData =
            serde_json::from_value(serde_json::json!({"value": value})).unwrap();
        let data: Rc<dyn Any> = Rc::new(dioxus::html::PlatformEventData::new(Box::new(data)));
        dom.runtime()
            .handle_event("input", Event::new(data, true), id);
    }

    #[test]
    fn in_server_name_editor_uses_live_name_and_preserves_failed_or_cancelled_edits() {
        dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
        type Requests = Rc<RefCell<Vec<String>>>;
        let requests: Requests = Rc::default();
        let mut dom = VirtualDom::new_with_props(
            |requests: Requests| {
                let state = use_signal(|| {
                    let mut s = crate::state::AppState::empty();
                    s.self_user = Some(crate::protocol::User {
                        pubkey: "profile-name-test".into(),
                        username: "Current name".into(),
                    });
                    s.profiles.insert(
                        "profile-name-test".into(),
                        crate::protocol::Profile {
                            pubkey: "profile-name-test".into(),
                            ..Default::default()
                        },
                    );
                    s
                });
                provide_context(state);
                use_context_provider(|| Signal::new(crate::settings::ClientSettings::default()));
                use_context_provider(|| {
                    let mut identity = crate::identity::Identity::restore_from_private_key(
                        "01".repeat(32),
                        "Stale name",
                    )
                    .unwrap();
                    identity.pubkey = "profile-name-test".into();
                    identity
                });
                use_context_provider(|| {
                    crate::state::GatewayTx(tokio::sync::mpsc::unbounded_channel().0)
                });
                use_context_provider(crate::nostr::service::NostrTx::test_channel);
                let rename = use_callback(move |name| {
                    requests.borrow_mut().push(name);
                    Err("rename failed".into())
                });
                provide_context(super::super::account::RenameAccount(rename));
                rsx! { ProfileEditor { class: "", "Profile" } }
            },
            requests.clone(),
        );
        let initial = dom.rebuild_to_vec();
        let trigger = labeled(&initial.edits, "Edit your profile");
        click(&dom, trigger);
        let opened = dom.render_checked();
        let field = labeled(&opened.edits, "Display name");
        let save = labeled(&opened.edits, "Save");
        let cancel = labeled(&opened.edits, "Cancel");
        let save_disabled = |edits: &[Mutation]| {
            edits.iter().find_map(|edit| match edit {
                Mutation::SetAttribute {
                    name: "disabled",
                    value,
                    id,
                    ..
                } if *id == save => Some(matches!(value, AttributeValue::Bool(true))),
                _ => None,
            })
        };
        assert_eq!(
            save_disabled(&opened.edits),
            Some(true),
            "nothing changed yet"
        );
        assert!(opened.edits.iter().any(|edit| matches!(edit,
            Mutation::SetAttribute { name: "value", value: AttributeValue::Text(value), id, .. } if *id == field && *value == "Current name"
        )));
        input(&dom, field, " \u{202e}New name\u{2029} ");
        assert_eq!(save_disabled(&dom.render_checked().edits), Some(false));
        click(&dom, save);
        assert_eq!(*requests.borrow(), vec!["New name"]);
        assert!(dom.render_checked().edits.iter().any(|edit| matches!(edit,
            Mutation::CreateTextNode { value, .. } if *value == "rename failed"
        )));
        input(&dom, field, "   ");
        dom.render_checked();
        click(&dom, save);
        assert_eq!(requests.borrow().len(), 1);
        click(&dom, cancel);
        let asked = dom.render_checked();
        assert!(asked.edits.iter().any(|edit| matches!(edit,
            Mutation::CreateTextNode { value, .. } if *value == crate::i18n::text("Discard changes?", &[])
        )), "closing over an edit asks first");
        click(&dom, labeled(&asked.edits, "Discard"));
        dom.render_checked();
        click(&dom, trigger);
        let reopened = dom.render_checked();
        let field = labeled(&reopened.edits, "Display name");
        assert!(reopened.edits.iter().any(|edit| matches!(edit,
            Mutation::SetAttribute { name: "value", value: AttributeValue::Text(value), id, .. } if *id == field && *value == "Current name"
        )));
        assert_eq!(requests.borrow().len(), 1);
    }
}

#[cfg(test)]
mod picker_race_tests {
    use super::*;
    use crate::render_check::Checked;
    use futures_util::poll;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    use tokio::sync::oneshot;

    #[derive(Clone, Copy)]
    struct Draft {
        generation: Signal<u64>,
        avatar: Signal<Option<String>>,
        banner: Signal<Option<String>>,
        error: Signal<Option<String>>,
    }

    fn fixture() -> (VirtualDom, Draft) {
        type Export = Rc<RefCell<Option<Draft>>>;
        let export: Export = Rc::default();
        let mut dom = VirtualDom::new_with_props(
            |export: Export| {
                let draft = Draft {
                    generation: use_signal(|| 1),
                    avatar: use_signal(|| None),
                    banner: use_signal(|| None),
                    error: use_signal(|| None),
                };
                *export.borrow_mut() = Some(draft);
                rsx! {}
            },
            export.clone(),
        );
        dom.rebuild_checked();
        let draft = export.borrow().unwrap();
        (dom, draft)
    }

    #[tokio::test]
    async fn a_newer_avatar_or_banner_wins_over_an_older_read_or_error() {
        for result in [Ok("old image".into()), Err("old error".into())] {
            for banner in [false, true] {
                let (_dom, mut draft) = fixture();
                let (finish, reading) = oneshot::channel();
                let mut old = Box::pin(load_profile_image(
                    1,
                    draft.generation,
                    draft.avatar,
                    draft.error,
                    std::future::ready(Ok(Some(()))),
                    |_| async move { reading.await.unwrap() },
                ));
                assert!(poll!(old.as_mut()).is_pending());
                draft.generation.set(2);
                let target = if banner { draft.banner } else { draft.avatar };
                load_profile_image(
                    2,
                    draft.generation,
                    target,
                    draft.error,
                    std::future::ready(Ok(Some(()))),
                    |_| std::future::ready(Ok("latest image".into())),
                )
                .await;
                finish.send(result.clone()).unwrap();
                old.await;
                assert_eq!(target.peek().as_deref(), Some("latest image"));
                assert!(draft.error.peek().is_none());
                if banner {
                    assert!(draft.avatar.peek().is_none());
                }
            }
        }
    }

    #[tokio::test]
    async fn a_stale_picker_never_reads_its_file_or_overwrites_the_current_error() {
        for picked in [Ok(Some(())), Ok(None), Err("old picker error".into())] {
            let (_dom, mut draft) = fixture();
            let reads = Rc::new(Cell::new(0));
            let counted = reads.clone();
            let (finish, picking) = oneshot::channel();
            let mut old = Box::pin(load_profile_image(
                1,
                draft.generation,
                draft.avatar,
                draft.error,
                async move { picking.await.unwrap() },
                move |_| {
                    counted.set(counted.get() + 1);
                    std::future::ready(Ok("old image".into()))
                },
            ));
            assert!(poll!(old.as_mut()).is_pending());
            draft.generation.set(2);
            load_profile_image::<(), _>(
                2,
                draft.generation,
                draft.banner,
                draft.error,
                std::future::ready(Err("current picker error".into())),
                |_| std::future::ready(Ok("unused".into())),
            )
            .await;
            finish.send(picked).unwrap();
            old.await;
            assert_eq!(reads.get(), 0);
            assert!(draft.avatar.peek().is_none());
            assert_eq!(draft.error.peek().as_deref(), Some("current picker error"));
        }
    }

    #[tokio::test]
    async fn cancelling_the_latest_selection_does_not_restore_an_older_pending_image() {
        let (_dom, mut draft) = fixture();
        let (finish, reading) = oneshot::channel();
        let mut old = Box::pin(load_profile_image(
            1,
            draft.generation,
            draft.avatar,
            draft.error,
            std::future::ready(Ok(Some(()))),
            |_| async move { reading.await.unwrap() },
        ));
        assert!(poll!(old.as_mut()).is_pending());
        draft.generation.set(2);
        load_profile_image::<(), _>(
            2,
            draft.generation,
            draft.avatar,
            draft.error,
            std::future::ready(Ok(None)),
            |_| std::future::ready(Err("cancelled pick must not be read".into())),
        )
        .await;
        finish.send(Ok("old image".into())).unwrap();
        old.await;
        assert!(draft.avatar.peek().is_none());
        assert!(draft.error.peek().is_none());
    }
}

#[cfg(test)]
mod account_avatar_tests {
    use crate::render_check::Checked;

    #[tokio::test]
    async fn a_dm_avatar_renders_from_disk_without_a_server_profile() {
        let root = crate::identity::test_config_dir();
        let owner = "ab".repeat(32);
        let blob = format!("{}.png", "cd".repeat(32));
        let data = "data:image/png;base64,YXZhdGFy";
        crate::avatar_cache::store(
            &root,
            vec![(owner.clone(), Some(format!("media:{blob}")), 1)],
        );
        crate::emoji::store_cached(&root, &blob, data);
        let mut dom = VirtualDom::new_with_props(
            |owner: String| {
                let state = use_signal(crate::state::AppState::empty);
                provide_context(state);
                rsx! { Avatar { pubkey: owner, name: "Peer", size: "w-8 h-8" } }
            },
            owner,
        );
        dom.rebuild_checked();
        gromi_rt::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                dom.wait_for_work().await;
                if dom.render_checked().edits.iter().any(|edit| matches!(edit,
                    Mutation::SetAttribute { name: "src", value: AttributeValue::Text(src), .. } if *src == data
                )) { break; }
            }
        }).await.unwrap();
        drop(dom);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn native_profile_picker_reads_an_extensionless_jpeg_and_keeps_it_crop_ready() {
        let root =
            std::env::temp_dir().join(format!("profile-picker-{}", crate::protocol::Id::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("selected-document");
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 4)
            .write_to(&mut bytes, image::ImageFormat::Jpeg)
            .unwrap();
        std::fs::write(&path, bytes.get_ref()).unwrap();
        let url = read_profile_image(&path, crate::image_edit::MAX_AVATAR_INPUT_BYTES).unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,"));
        assert_eq!(crate::image_edit::data_url_bytes(&url), *bytes.get_ref());
        assert!(crate::image_edit::decode(&url, crate::image_edit::MAX_AVATAR_INPUT_BYTES).is_ok());
        assert!(
            read_profile_image(&path, 16)
                .unwrap_err()
                .contains("too big")
        );
        std::fs::write(&path, b"This is not an image").unwrap();
        assert!(
            read_profile_image(&path, 1024)
                .unwrap_err()
                .contains("not a supported image")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    use super::*;
    use dioxus::core::{AttributeValue, Mutation};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn cached_account_avatar_renders_and_updates_without_a_gateway() {
        type Export = Rc<RefCell<Option<Signal<crate::state::AppState>>>>;
        let export: Export = Rc::new(RefCell::new(None));
        let mut dom = VirtualDom::new_with_props(
            |export: Export| {
                let state = use_signal(|| {
                    let mut state = crate::state::AppState::empty();
                    state.account_pictures = Some((
                        "self".into(),
                        crate::profile::LocalProfile {
                            avatar: Some("data:image/png;base64,Zmlyc3Q=".into()),
                            ..Default::default()
                        }
                        .into(),
                    ));
                    state.profiles.insert(
                        "self".into(),
                        crate::protocol::Profile {
                            pubkey: "self".into(),
                            avatar: None,
                            ..Default::default()
                        },
                    );
                    state
                });
                provide_context(state);
                *export.borrow_mut() = Some(state);
                rsx! { Avatar { pubkey: "self", name: "Self", size: "w-8 h-8", account: true } }
            },
            export.clone(),
        );
        let has_source = |edits: &[Mutation], expected: &str| {
            edits.iter().any(|edit| matches!(edit,
            Mutation::SetAttribute { name: "src", value: AttributeValue::Text(src), .. } if *src == expected
        ))
        };
        let initial = dom.rebuild_to_vec().edits;
        assert!(initial.iter().any(|edit| matches!(
            edit,
            Mutation::SetAttribute {
                name: "draggable",
                value: AttributeValue::Bool(false),
                ..
            }
        )));
        assert!(has_source(&initial, "data:image/png;base64,Zmlyc3Q="));
        let mut state = export.borrow().unwrap();
        state.write().account_pictures = Some((
            "self".into(),
            crate::profile::LocalProfile {
                avatar: Some("data:image/png;base64,bmV3".into()),
                ..Default::default()
            }
            .into(),
        ));
        assert!(has_source(
            &dom.render_checked().edits,
            "data:image/png;base64,bmV3"
        ));
    }
}
