use dioxus::prelude::*;

pub use crate::guild_settings_form::GuildTab;
pub(crate) use crate::guild_settings_form::provenance;
use crate::guild_settings_form::{self as form, Draft};
use crate::identity::truncate_pubkey;
use crate::protocol::{ClientMessage, Id, JoinGate, MemberSort};
use crate::state::{use_app_state, use_gateway};

#[component]
pub fn GuildSettingsDialog(
    guild_id: Id,
    #[props(default = GuildTab::Overview)] open_on: GuildTab,
    on_close: EventHandler<()>,
) -> Element {
    let mut state = use_app_state();
    let gateway = use_gateway();

    let guild = use_memo(move || {
        state
            .read()
            .guilds
            .iter()
            .find(|g| g.id == guild_id)
            .cloned()
    });
    let invite = use_memo(move || state.read().invites.get(&guild_id).cloned());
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
    let can = form::abilities(&state.read(), guild_id);
    let (can_ban, can_kick, can_emojis, can_manage, can_roles, can_sounds) = (
        can.ban, can.kick, can.emojis, can.manage, can.roles, can.sounds,
    );

    {
        let gw = gateway.clone();
        let fetch_bans = can_ban;
        use_hook(move || form::open(&gw, guild_id, fetch_bans));
    }

    let initial = use_hook(move || {
        let s = state.read();
        let guild = s.guilds.iter().find(|g| g.id == guild_id);
        guild.map(|g| Draft::of(g, &s.server_info.limits))
    });
    let mut name = use_signal(|| initial.as_ref().map(|d| d.name.clone()).unwrap_or_default());
    let mut description = use_signal(|| {
        initial
            .as_ref()
            .map(|d| d.description.clone())
            .unwrap_or_default()
    });
    let mut icon = use_signal(|| initial.as_ref().and_then(|d| d.icon.clone()));
    let mut banner = use_signal(|| initial.as_ref().and_then(|d| d.banner.clone()));
    let mut private = use_signal(|| initial.as_ref().is_some_and(|d| d.private));
    let mut retention = use_signal(|| {
        initial
            .as_ref()
            .map(|d| d.retention.clone())
            .unwrap_or_default()
    });
    let mut gate = use_signal(|| initial.as_ref().map(|d| d.gate).unwrap_or_default());
    let rules = use_signal(|| {
        initial
            .as_ref()
            .map(|d| d.rules.clone())
            .unwrap_or_default()
    });
    let mut leveling = use_signal(|| {
        initial
            .as_ref()
            .map(|d| d.leveling.clone())
            .unwrap_or_default()
    });
    let mut panic_mode = use_signal(|| initial.as_ref().is_some_and(|d| d.panic_mode));
    let mut editing_rules = use_signal(|| false);
    let mut upload_note = use_signal(|| None::<String>);
    let mut copied = use_signal(|| false);
    let mut saved = use_signal(|| false);
    let mut phase = use_signal(|| SavePhase::Idle);
    let mut asking_discard = use_signal(|| false);
    let mut awaiting_echo = use_signal(|| false);

    use_hook(|| {
        super::focus::remember_opener();
        super::focus::focus_first(DIALOG);
    });
    use_drop(super::focus::restore_opener);

    // What we picked is a data URL; what comes back is a `media:` sentinel for
    // the same bytes, so adopting the echo is what stops the form reading dirty.
    use_effect(move || {
        let Some(g) = guild() else { return };
        if *awaiting_echo.peek() {
            awaiting_echo.set(false);
            icon.set(g.icon_image);
            banner.set(g.banner);
        }
    });

    let Some(g) = guild() else {
        return rsx! { Fragment {} };
    };

    let retention_cap = state.read().server_info.limits.max_message_retention_days;
    let changes = form::changes(
        &g,
        &state.read().server_info.limits,
        &Draft {
            name: name(),
            description: description(),
            icon: icon(),
            banner: banner(),
            private: private(),
            retention: retention(),
            gate: gate(),
            rules: rules(),
            leveling: leveling(),
            panic_mode: panic_mode(),
        },
    );
    let dirty = changes.dirty();
    let name_empty = changes.name_empty;

    // "Saved." shows once the echo makes the form clean, then the bar hides.
    if !dirty && phase() == SavePhase::Saving {
        phase.set(SavePhase::Saved);
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if phase() == SavePhase::Saved {
                phase.set(SavePhase::Idle);
            }
        });
    }

    let mut save_all = {
        let gateway = gateway.clone();
        let changes = changes.clone();
        move |()| {
            if changes.name_empty {
                return;
            }
            if changes.profile {
                awaiting_echo.set(true);
            }
            for message in changes.messages(guild_id) {
                gateway.send(message);
            }
            saved.set(true);
            phase.set(SavePhase::Saving);
            spawn(async move {
                tokio::time::sleep(SAVE_PATIENCE).await;
                if phase() == SavePhase::Saving {
                    phase.set(SavePhase::Idle);
                }
            });
        }
    };
    let reset = use_callback(move |()| {
        let Some(g) = guild.peek().clone() else { return };
        let d = Draft::of(&g, &state.peek().server_info.limits);
        name.set(d.name);
        description.set(d.description);
        icon.set(d.icon);
        banner.set(d.banner);
        private.set(d.private);
        retention.set(d.retention);
        gate.set(d.gate);
        let mut rules = rules;
        rules.set(d.rules);
        leveling.set(d.leveling);
        panic_mode.set(d.panic_mode);
        upload_note.set(None);
        editing_rules.set(false);
        phase.set(SavePhase::Idle);
    });
    let try_close = use_callback(move |()| {
        if dirty {
            asking_discard.set(true);
        } else {
            on_close.call(());
        }
    });

    // A short `/image-data/` path, not the base64 original: inlined, a 2 MB
    // banner rode the dialog's first edit and held the whole dialog back.
    let icon_preview = icon().and_then(|i| crate::image_assets::media_uri(&state.read(), &i));
    let banner_preview = banner().and_then(|b| crate::image_assets::media_uri(&state.read(), &b));
    // Only the tabs this member may use: Manage roles alone opens this dialog
    // on its Roles tab, and must not be shown forms the server will refuse.
    let allowed = form::tabs(can);
    let menu = form::menu(&allowed);
    let first_tab = allowed.first().copied().unwrap_or(GuildTab::Overview);
    let mut tab = use_signal(move || open_on);
    let current = if allowed.contains(&tab()) {
        tab()
    } else {
        first_tab
    };
    let tab_title = crate::i18n::label(current.label());
    let tab_blurb = crate::i18n::label(current.blurb());
    let emoji_count = state.read().emojis_of(guild_id).len();
    let sound_count = state.read().sounds_of(guild_id).len();
    let meter = |t: GuildTab| match t {
        GuildTab::Emoji => Some((emoji_count, crate::protocol::MAX_EMOJIS_PER_GUILD)),
        GuildTab::Soundboard => Some((sound_count, crate::protocol::MAX_SOUNDS_PER_GUILD)),
        _ => None,
    };
    let unsaved_in: Vec<String> = allowed
        .iter()
        .filter(|t| changes.unsaved(**t))
        .map(|t| crate::i18n::label(t.label()).to_string())
        .collect();
    let bar = match phase() {
        _ if dirty && phase() != SavePhase::Saving => Some(BarState::Unsaved),
        SavePhase::Saving => Some(BarState::Saving),
        SavePhase::Saved => Some(BarState::Saved),
        SavePhase::Idle => None,
    };
    let (sort_value, sort_label) = match g.leveling.member_sort {
        MemberSort::Name => ("name", "By name"),
        MemberSort::Level => ("level", "By level"),
        MemberSort::Role => ("role", "By role"),
        MemberSort::Rank => ("rank", "By rank"),
    };
    let gw_sort = gateway.clone();

    let gate_value = match gate() {
        JoinGate::Open => "open",
        JoinGate::Rules => "rules",
        JoinGate::Pow => "pow",
        JoinGate::RulesAndPow => "rules_and_pow",
    };

    let guild_picture = {
        let src = g.icon_image.as_deref().and_then(|i| crate::image_assets::media_uri(&state.read(), i));
        let tint = crate::identity::signature_accent(&g.id.to_string());
        rsx! {
            span { class: "dxf-gs-picture", style: "color: {tint}; background-color: color-mix(in srgb, {tint} 16%, transparent);",
                if let Some(src) = src {
                    img { src: "{src}", alt: "" }
                } else {
                    {g.icon.clone().unwrap_or_else(|| super::guilds::initials(&g.name))}
                }
            }
        }
    };

    rsx! {
        div {
            class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
            onclick: move |_| try_close.call(()),
            super::form_kit::KitStyle {}
            style { {include_str!("../../assets/guild_settings.css")} }
            div {
                id: DIALOG,
                // Fixed, not shrink-wrapped, so switching tabs moves nothing.
                class: "dxf-sheet dxf-modal-in dxf-kit-dialog dxf-gs-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "dxf-gs-title",
                "data-dxf-steady": "true",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    if super::focus::trap(&e, DIALOG) {
                        try_close.call(());
                    }
                },
                super::form_kit::DialogHead {
                    title_id: "dxf-gs-title",
                    title: crate::i18n::text("Guild settings", &[]),
                    sub: g.name.clone(),
                    picture: guild_picture,
                    on_close: move |_| try_close.call(()),
                }
                div { class: "dxf-gs-body",
                    nav { class: "dxf-gs-nav", aria_label: crate::i18n::text("Guild settings", &[]),
                        for (group, tabs) in menu.iter().cloned() {
                            div { key: "{group}", class: "dxf-gs-group",
                                div { class: "dxf-kit-overline dxf-gs-group-title", {crate::i18n::label(group)} }
                                for t in tabs.iter().copied() {
                                    {
                                        let label = crate::i18n::label(t.label()).to_string();
                                        let count = meter(t).map(|(n, max)| if n >= max {
                                            crate::i18n::text("FULL", &[])
                                        } else {
                                            format!("{n}/{max}")
                                        });
                                        let full = meter(t).is_some_and(|(n, max)| n >= max);
                                        let unsaved = changes.unsaved(t);
                                        rsx! {
                                            button {
                                                key: "{label}",
                                                r#type: "button",
                                                class: "dxf-gs-nav-item",
                                                aria_current: if current == t { "page" } else { "false" },
                                                aria_label: if unsaved { crate::i18n::text("{0}, unsaved changes", std::slice::from_ref(&label)) } else { label.clone() },
                                                title: "{label}",
                                                onclick: move |_| tab.set(t),
                                                {super::form_kit::icon(tab_icon(t))}
                                                span { class: "dxf-gs-nav-label", "{label}" }
                                                if let Some(count) = count {
                                                    span { class: if full { "dxf-gs-nav-count dxf-gs-full" } else { "dxf-gs-nav-count" }, "{count}" }
                                                }
                                                if unsaved {
                                                    span {
                                                        class: "dxf-gs-dot",
                                                        title: crate::i18n::text("Unsaved changes here", &[]),
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "dxf-gs-main",
                        div { class: "dxf-gs-tab-head",
                            div { class: "dxf-gs-tab-text",
                                div { class: "dxf-gs-tab-title-row",
                                    h3 { class: "dxf-kit-display dxf-gs-tab-title", "{tab_title}" }
                                    if current.applies_at_once() {
                                        AtOnceChip {}
                                    }
                                }
                                p { class: "dxf-kit-help", "{tab_blurb}" }
                            }
                            if let Some((n, max)) = meter(current) {
                                Meter { n, max }
                            }
                        }
                        div { class: "dxf-gs-scroll",
                        div { class: "space-y-4 [&>*:first-child]:border-t-0 [&>*:first-child]:pt-0",
                            if current == GuildTab::Overview {
                                div {
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Identity", &[])}
                                    }
                                    input {
                                        class: "w-full bg-transparent border border-[var(--border)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none transition-colors",
                                        placeholder: crate::i18n::text("Guild name", &[]),
                                        maxlength: form::NAME_MAX_CHARS as i64,
                                        value: "{name}",
                                        oninput: move |e| { saved.set(false); name.set(e.value()); },
                                    }
                                    if name_empty {
                                        div { class: "text-[10px] text-[var(--danger)] mt-1", {crate::i18n::text("A guild needs a name.", &[])} }
                                    }
                                    textarea {
                                        class: "w-full mt-2 bg-transparent border border-[var(--border)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none transition-colors resize-none",
                                        rows: 2,
                                        maxlength: form::DESCRIPTION_MAX_CHARS as i64,
                                        placeholder: crate::i18n::text("Describe this guild…", &[]),
                                        value: "{description}",
                                        oninput: move |e| { saved.set(false); description.set(e.value()); },
                                    }
                                    div { class: "flex items-center gap-3 mt-2",
                                        div { class: "shrink-0 text-center",
                                            if let Some(src) = icon_preview {
                                                img {
                                                    class: "w-10 h-10 rounded-md object-cover border border-[var(--border)]",
                                                    src: "{src}", alt: crate::i18n::text("guild icon", &[]),
                                                    "data-gif-hover": "true",
                                                }
                                            } else {
                                                div { class: "w-10 h-10 rounded-md border border-dashed border-[var(--border)] flex items-center justify-center text-[10px] text-[var(--text-dim)]",
                                                    {crate::i18n::text("none", &[])}
                                                }
                                            }
                                            div { class: "text-[9px] text-[var(--text-dim)] mt-0.5", {crate::i18n::text("Icon", &[])} }
                                        }
                                        div { class: "flex-1 min-w-0 text-center",
                                            if let Some(src) = banner_preview {
                                                img {
                                                    class: "w-full h-10 rounded-md object-cover border border-[var(--border)]",
                                                    src: "{src}", alt: crate::i18n::text("guild banner", &[]),
                                                }
                                            } else {
                                                div { class: "w-full h-10 rounded-md border border-dashed border-[var(--border)] flex items-center justify-center text-[10px] text-[var(--text-dim)]",
                                                    {crate::i18n::text("no banner", &[])}
                                                }
                                            }
                                            div { class: "text-[9px] text-[var(--text-dim)] mt-0.5",
                                                {crate::i18n::text("Banner — shown above the channel list", &[])}
                                            }
                                        }
                                    }
                                    div { class: "flex flex-wrap gap-2 mt-2",
                                        ImagePickButton {
                                            label: crate::i18n::text("Icon…", &[]),
                                            shape: crate::features::image_editor::CropShape::Square,
                                            onpicked: move |(url, note): (Option<String>, Option<String>)| {
                                                upload_note.set(note);
                                                if url.is_some() {
                                                    saved.set(false);
                                                    icon.set(url);
                                                }
                                            },
                                        }
                                        if icon().is_some() {
                                            button {
                                                class: "rounded px-2 py-1 text-[10px] uppercase tracking-wider text-[var(--text-dim)] hover:text-[var(--danger)] transition-colors",
                                                onclick: move |_| { saved.set(false); icon.set(None); },
                                                {crate::i18n::text("Clear icon", &[])}
                                            }
                                        }
                                        ImagePickButton {
                                            label: crate::i18n::text("Banner…", &[]),
                                            shape: crate::features::image_editor::CropShape::Banner,
                                            onpicked: move |(url, note): (Option<String>, Option<String>)| {
                                                upload_note.set(note);
                                                if url.is_some() {
                                                    saved.set(false);
                                                    banner.set(url);
                                                }
                                            },
                                        }
                                        if banner().is_some() {
                                            button {
                                                class: "rounded px-2 py-1 text-[10px] uppercase tracking-wider text-[var(--text-dim)] hover:text-[var(--danger)] transition-colors",
                                                onclick: move |_| { saved.set(false); banner.set(None); },
                                                {crate::i18n::text("Clear banner", &[])}
                                            }
                                        }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                                        {crate::i18n::text("Icon: square works best. Banner: wide (about 4:1). ", &[])}
                                        {crate::i18n::label(crate::features::profiles::IMAGE_HELP)}
                                    }
                                    if let Some(note) = upload_note() {
                                        div { class: "text-[10px] text-[var(--warn)] mt-1", "{note}" }
                                    }
                                }
                            }
                            if current == GuildTab::Access {
                                div { class: "border-t border-[var(--border)] pt-3",
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Visibility", &[])}
                                    }
                                    label { class: "flex items-center gap-2 text-xs text-[var(--text)] cursor-pointer select-none",
                                        input {
                                            r#type: "checkbox",
                                            checked: private(),
                                            onchange: move |_| { saved.set(false); private.toggle(); },
                                        }
                                        span { {crate::i18n::text("Private (invite-only)", &[])} }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                                        {crate::i18n::text("Private guilds are hidden from the browse directory; people join with the invite code below.", &[])}
                                    }
                                }
                                div { class: "border-t border-[var(--border)] pt-3",
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Invite code", &[])}
                                    }
                                    div { class: "flex items-center gap-2",
                                        code { class: "flex-1 px-2 py-1 rounded border border-[var(--border)] text-xs text-[var(--text)] select-all truncate",
                                            {invite().unwrap_or_else(|| "…".into())}
                                        }
                                        button {
                                            class: "dxf-btn-quiet dxf-btn-sm",
                                            onclick: move |_| {
                                                if let Some(code) = invite() {
                                                    copied.set(crate::clipboard::copy_text(&code));
                                                }
                                            },
                                            if copied() { {crate::i18n::text("Copied!", &[])} } else { {crate::i18n::text("Copy", &[])} }
                                        }
                                        button {
                                            class: "dxf-btn-quiet dxf-btn-sm",
                                            title: crate::i18n::text("Invalidate the current code and mint a new one", &[]),
                                            onclick: {
                                                let gateway = gateway.clone();
                                                move |_| {
                                                    copied.set(false);
                                                    crate::invites::rotate(&gateway, guild_id);
                                                }
                                            },
                                            {crate::i18n::text("Rotate", &[])}
                                        }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                                        {crate::i18n::text("Rotating takes effect at once — it is not held for the Save button.", &[])}
                                    }
                                }
                                div { class: "border-t border-[var(--border)] pt-3",
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Community safety", &[])}
                                    }
                                    div { class: "flex items-center gap-2",
                                        span { class: "text-xs text-[var(--text-muted)] flex-1", {crate::i18n::text("New members must…", &[])} }
                                        select {
                                            class: "bg-[var(--panel-solid)] border border-[var(--border)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none",
                                            value: "{gate_value}",
                                            onchange: move |e| {
                                                saved.set(false);
                                                gate.set(match e.value().as_str() {
                                                    "rules" => JoinGate::Rules,
                                                    "pow" => JoinGate::Pow,
                                                    "rules_and_pow" => JoinGate::RulesAndPow,
                                                    _ => JoinGate::Open,
                                                });
                                            },
                                            option { value: "open", {crate::i18n::text("join freely", &[])} }
                                            option { value: "rules", {crate::i18n::text("accept rules", &[])} }
                                            option { value: "pow", {crate::i18n::text("solve a challenge", &[])} }
                                            option { value: "rules_and_pow", {crate::i18n::text("accept rules and solve a challenge", &[])} }
                                        }
                                    }
                                    if gate().asks_rules() {
                                        if editing_rules() {
                                            RulesEditor { rules, saved, on_done: move |_| editing_rules.set(false) }
                                        } else {
                                            div { class: "flex items-start gap-2 mt-2",
                                                div {
                                                    class: "flex-1 min-w-0 border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--text-muted)]",
                                                    style: "max-height: 6rem; overflow: hidden;",
                                                    if rules().trim().is_empty() {
                                                        span { class: "italic text-[var(--text-dim)]", {crate::i18n::text("No rules written yet.", &[])} }
                                                    } else {
                                                        crate::features::markup::Markup { content: rules(), markdown: true, guild_id: None, extra: Vec::new(), mentions: Vec::new() }
                                                    }
                                                }
                                                button {
                                                    class: "dxf-btn-quiet dxf-btn-sm shrink-0",
                                                    onclick: move |_| editing_rules.set(true),
                                                    {crate::i18n::text("Edit rules", &[])}
                                                }
                                            }
                                        }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-2",
                                        match gate() {
                                            JoinGate::Open => crate::i18n::text("Anyone can join instantly.", &[]),
                                            JoinGate::Rules => crate::i18n::text("Members see the rules and must accept before joining.", &[]),
                                            JoinGate::Pow => crate::i18n::text("Members' devices solve a proof-of-work — slows automated raids.", &[]),
                                            JoinGate::RulesAndPow => crate::i18n::text("Members accept the rules, then their devices solve a proof-of-work.", &[]),
                                        }
                                    }
                                    label { class: "flex items-center gap-2 mt-3 text-xs cursor-pointer select-none",
                                        input {
                                            r#type: "checkbox",
                                            checked: panic_mode(),
                                            onchange: move |_| { saved.set(false); panic_mode.toggle(); },
                                        }
                                        span {
                                            class: if panic_mode() { "text-[var(--warn)] font-medium" } else { "text-[var(--text)]" },
                                            {crate::i18n::text("🚨 Lockdown — reject all new joins", &[])}
                                        }
                                    }
                                }
                            }
                            if current == GuildTab::Moderation {
                                div { class: "border-t border-[var(--edge)] pt-3",
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Message retention", &[])}
                                    }
                                    div { class: "flex items-center gap-2",
                                        input {
                                            class: "w-24 bg-transparent border border-[var(--edge)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none transition-colors",
                                            r#type: "number",
                                            min: "1",
                                            max: retention_cap.unwrap_or(3650).to_string(),
                                            placeholder: match retention_cap {
                                                Some(cap) => cap.to_string(),
                                                None => crate::i18n::text("forever", &[]),
                                            },
                                            value: "{retention}",
                                            oninput: move |e| { saved.set(false); retention.set(e.value()); },
                                        }
                                        span { class: "text-xs text-[var(--text-muted)] flex-1", {crate::i18n::text("days", &[])} }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                                        match retention_cap {
                                            Some(cap) => rsx! { {crate::i18n::text("Messages older than this are deleted (hourly sweep). This server keeps them at most {0} days, which also applies when blank.", &[cap.to_string()])} },
                                            None => rsx! { {crate::i18n::text("Messages older than this are deleted (hourly sweep). Blank keeps everything forever.", &[])} },
                                        }
                                    }
                                }
                                if can_kick || can_ban {
                                    ByKeyModeration { guild_id, can_kick, can_ban }
                                }
                                if can_ban {
                                    div { class: "border-t border-[var(--border)] pt-3",
                                        div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                            {crate::i18n::text("Bans", &[])}
                                        }
                                        if bans().is_empty() {
                                            div { class: "text-xs text-[var(--text-dim)]", {crate::i18n::text("Nobody is banned.", &[])} }
                                        }
                                        div { style: "max-height: 18rem; overflow-y: auto;",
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
                                                        div {
                                                            key: "{banned.pubkey}",
                                                            class: "flex items-center gap-2 py-1",
                                                            span { class: "text-xs text-[var(--text)] truncate flex-1",
                                                                title: "{banned.pubkey}",
                                                                "{banned.username} "
                                                                span { class: "font-mono text-[10px] text-[var(--text-dim)]",
                                                                    "{truncate_pubkey(&banned.pubkey)}"
                                                                }
                                                            }
                                                            button {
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
                                            if more_bans {
                                                button { class: "dxf-btn-quiet dxf-btn-sm", onclick: move |_| load_bans.call(()), {crate::i18n::text("Load more", &[])} }
                                            }
                                        }
                                    }
                                }
                                div { class: "border-t border-[var(--border)] pt-3",
                                    AuditLog { guild_id }
                                }
                            }
                            if current == GuildTab::Leveling {
                                crate::features::guild_leveling::LevelingEditor { guild_id, draft: leveling }
                            }
                            if current == GuildTab::Roles && can_roles {
                                div {
                                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                                        {crate::i18n::text("Member list order", &[])}
                                    }
                                    if can_manage {
                                        select {
                                            class: "w-64 bg-[var(--panel-solid)] border border-[var(--border)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none",
                                            value: "{sort_value}",
                                            onchange: move |e| {
                                                let next = match e.value().as_str() {
                                                    "level" => MemberSort::Level,
                                                    "role" => MemberSort::Role,
                                                    "rank" => MemberSort::Rank,
                                                    _ => MemberSort::Name,
                                                };
                                                if let Some(g) = guild() {
                                                    gw_sort.send(form::sort_members(&g, &mut leveling.write(), next));
                                                }
                                            },
                                            option { value: "name", {crate::i18n::text("By name", &[])} }
                                            option { value: "level", {crate::i18n::text("By level — most experienced first", &[])} }
                                            option { value: "role", {crate::i18n::text("By role — in the order below", &[])} }
                                            option { value: "rank", {crate::i18n::text("By rank — highest first", &[])} }
                                        }
                                    } else {
                                        div { class: "text-xs text-[var(--text)]", {crate::i18n::label(sort_label)} }
                                    }
                                    div { class: "text-[10px] text-[var(--text-dim)] mt-1",
                                        {crate::i18n::text("Applies at once. Whoever is online or in voice still comes first; by role or by rank, each online member is listed under their highest role or their rank.", &[])}
                                    }
                                }
                                div { class: "border-t border-[var(--border)] pt-3",
                                    crate::features::roles::RolesEditor { guild_id }
                                }
                            }
                            if current == GuildTab::Emoji && can_emojis {
                                EmojiSettings { guild_id }
                            }
                            if current == GuildTab::Soundboard && can_sounds {
                                crate::features::soundboard::SoundSettings { guild_id }
                            }
                        }
                        }
                        if let Some(bar) = bar {
                            div { class: "dxf-gs-float", role: "status",
                                match bar {
                                    BarState::Unsaved => rsx! {
                                        span { class: "dxf-gs-dot" }
                                        span { class: "dxf-gs-float-text",
                                            if name_empty {
                                                span { class: "dxf-kit-error", {crate::i18n::text("A guild needs a name.", &[])} }
                                            } else {
                                                {crate::i18n::text("Unsaved changes in {0}", &[unsaved_in.join(", ")])}
                                            }
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-btn-quiet",
                                            onclick: move |_| reset.call(()),
                                            {crate::i18n::text("Discard", &[])}
                                        }
                                        button {
                                            r#type: "button",
                                            class: "dxf-cta",
                                            disabled: name_empty,
                                            onclick: move |_| save_all(()),
                                            {super::form_kit::icon(super::icons::CHECK)}
                                            {crate::i18n::text("Save changes", &[])}
                                        }
                                    },
                                    BarState::Saving => rsx! {
                                        span { class: "dxf-gs-float-text", {crate::i18n::text("Saving…", &[])} }
                                    },
                                    BarState::Saved => rsx! {
                                        span { class: "dxf-gs-saved", {super::form_kit::icon(super::icons::CHECK)} }
                                        span { class: "dxf-gs-float-text", {crate::i18n::text("Saved.", &[])} }
                                    },
                                }
                            }
                        }
                    }
                }
                if asking_discard() {
                    super::form_kit::DiscardPrompt {
                        on_keep: move |_| {
                            asking_discard.set(false);
                            super::focus::focus_first(DIALOG);
                        },
                        on_discard: move |_| {
                            asking_discard.set(false);
                            on_close.call(());
                        },
                    }
                }
            }
        }
    }
}

const DIALOG: &str = "dxf-gs-dialog";
/// How long "Saving…" waits for the echo before the bar goes back to unsaved.
const SAVE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, Copy, PartialEq)]
enum SavePhase {
    Idle,
    Saving,
    Saved,
}

#[derive(Clone, Copy, PartialEq)]
enum BarState {
    Unsaved,
    Saving,
    Saved,
}

fn tab_icon(t: GuildTab) -> &'static str {
    use super::icons;
    match t {
        GuildTab::Overview => icons::GEAR,
        GuildTab::Access => icons::SHIELD,
        GuildTab::Moderation => icons::USER_X,
        GuildTab::Leveling => icons::AWARD,
        GuildTab::Roles => icons::USERS,
        GuildTab::Emoji => icons::SMILE,
        GuildTab::Soundboard => icons::SOUNDBOARD,
    }
}

/// Marks a tab or card whose changes are sent when made, not with Save.
#[component]
pub(crate) fn AtOnceChip() -> Element {
    rsx! {
        span { class: "dxf-gs-chip", {super::form_kit::icon(super::icons::CLOCK)} {crate::i18n::text("Applies at once", &[])} }
    }
}

#[component]
pub(crate) fn Meter(n: usize, max: usize) -> Element {
    let full = n >= max;
    let pct = (n * 100).checked_div(max).map_or(100, |p| p.min(100));
    rsx! {
        div { class: if full { "dxf-gs-meter dxf-gs-full" } else { "dxf-gs-meter" },
            span { class: "dxf-gs-meter-text", "{n}/{max}" }
            span {
                class: "dxf-gs-meter-track",
                role: "meter",
                aria_valuemin: "0",
                aria_valuemax: "{max}",
                aria_valuenow: "{n}",
                aria_label: crate::i18n::text("{0} of {1} used", &[n.to_string(), max.to_string()]),
                span { class: "dxf-gs-meter-fill", style: "width: {pct}%;" }
            }
        }
    }
}

#[component]
fn AuditLog(guild_id: Id) -> Element {
    let state = use_app_state();
    let entries = use_memo(move || form::audit_shown(&state.read(), guild_id));

    rsx! {
        div {
            div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1",
                {crate::i18n::text("Audit log", &[])}
            }
            if entries().is_empty() {
                div { class: "text-[10px] text-[var(--text-dim)]", {crate::i18n::text("No moderation actions yet.", &[])} }
            }
            div { class: "max-h-72 overflow-y-auto space-y-0.5",
                for e in entries().iter().cloned() {
                    {
                        let actor = state.read().display_name(&e.actor_pubkey);
                        rsx! {
                            div {
                                key: "{e.at_ms}-{e.action}-{e.target}",
                                class: "text-[10px] text-[var(--text-dim)] font-mono flex gap-2",
                                span {
                                    class: "truncate text-[var(--text-muted)] shrink-0",
                                    title: "{e.actor_pubkey}",
                                    "{actor}"
                                }
                                span { class: "text-[var(--accent-strong)]", {crate::i18n::label(&e.action)} }
                                span { class: "truncate", "{truncate_pubkey(&e.target)}" }
                                if !e.detail.is_empty() {
                                    span { class: "truncate text-[var(--text-muted)]", "{e.detail}" }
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
pub(crate) fn ImagePickButton(
    #[props(into)] label: String,
    shape: crate::features::image_editor::CropShape,
    onpicked: EventHandler<(Option<String>, Option<String>)>,
) -> Element {
    let mut editing = use_signal(|| None::<String>);
    rsx! {
        if let Some(src) = editing() {
            crate::features::image_editor::ImageEditor {
                src,
                shape,
                on_cancel: move |_| editing.set(None),
                on_apply: move |cropped: String| {
                    editing.set(None);
                    onpicked.call(crate::features::profiles::embed_image(cropped));
                },
            }
        }
        label { class: "dxf-btn-quiet dxf-btn-sm",
            "{label}"
            input {
                r#type: "file",
                accept: "image/*",
                style: "display:none",
                onchange: move |evt| {
                    let files = evt.files();
                    let onpicked = onpicked;
                    spawn(async move {
                        let Some(file) = files.into_iter().next() else { return };
                        match file.read_bytes().await {
                            Ok(bytes) => {
                                let mime = crate::features::profiles::image_mime(
                                    file.content_type(),
                                );
                                if let Err(msg) =
                                    crate::features::profiles::check_image(&bytes, &mime, shape.input_limit())
                                {
                                    onpicked.call((None, Some(msg)));
                                    return;
                                }
                                editing.set(Some(crate::features::profiles::to_data_url(
                                    &bytes, &mime,
                                )));
                            }
                            Err(_) => {
                                onpicked.call((None, Some("Couldn't read that file.".into())));
                            }
                        }
                    });
                },
            }
        }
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
        div { class: "border-t border-[var(--border)] pt-3",
            div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-1.5",
                {crate::i18n::text("Kick or ban by key", &[])}
            }
            match confirm() {
                None => rsx! {
                    div { class: "flex items-center gap-2",
                        input {
                            class: "flex-1 bg-transparent border border-[var(--edge)] focus:border-[var(--accent)] rounded px-2 py-1 text-xs text-[var(--text)] outline-none transition-colors font-mono",
                            placeholder: crate::i18n::text("npub1… or hex key", &[]),
                            value: "{input}",
                            oninput: move |e| { error.set(None); input.set(e.value()); },
                        }
                        if can_kick {
                            button { class: "dxf-btn-quiet dxf-btn-sm", onclick: move |_| ask(ByKey::Kick), {crate::i18n::text("Kick", &[])} }
                        }
                        if can_ban {
                            button { class: "dxf-btn-danger dxf-btn-sm", onclick: move |_| ask(ByKey::Ban), {crate::i18n::text("Ban", &[])} }
                        }
                    }
                    if let Some(e) = error() {
                        div { class: "text-[10px] text-[var(--danger)] mt-1", {crate::i18n::message(&e)} }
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
                        div { class: "text-xs text-[var(--text-muted)] mb-1.5", "{question}" }
                        div { class: "flex items-center gap-2",
                            button {
                                class: "dxf-btn-danger dxf-btn-sm",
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
                            button { class: "dxf-btn-quiet dxf-btn-sm", onclick: move |_| confirm.set(None), {crate::i18n::text("Cancel", &[])} }
                        }
                    }
                }
            }
        }
    }
}

/// The rules are markdown and up to `RULES_MAX_CHARS` long; the three-line
/// field they had cut both short.
#[component]
fn RulesEditor(rules: Signal<String>, saved: Signal<bool>, on_done: EventHandler<()>) -> Element {
    let mut preview = use_signal(|| false);
    let count = rules().chars().count();
    let tab = |on: bool| {
        if on {
            "dxf-btn-quiet dxf-btn-sm text-[var(--accent-strong)]"
        } else {
            "dxf-btn-quiet dxf-btn-sm"
        }
    };
    rsx! {
        div { class: "mt-2",
            div { class: "flex items-center gap-1 mb-1.5",
                button { class: tab(!preview()), aria_pressed: "{!preview()}", onclick: move |_| preview.set(false), {crate::i18n::text("Write", &[])} }
                button { class: tab(preview()), aria_pressed: "{preview()}", onclick: move |_| preview.set(true), {crate::i18n::text("Preview", &[])} }
                div { class: "flex-1" }
                button { class: "dxf-cta dxf-btn-sm", onclick: move |_| on_done.call(()), {crate::i18n::text("Done", &[])} }
            }
            if preview() {
                div {
                    class: "border border-[var(--border)] rounded px-3 py-2 text-sm text-[var(--text)]",
                    style: "height: 18rem; overflow-y: auto;",
                    if rules().trim().is_empty() {
                        span { class: "italic text-[var(--text-dim)]", {crate::i18n::text("No rules written yet.", &[])} }
                    } else {
                        crate::features::markup::Markup { content: rules(), markdown: true, guild_id: None, extra: Vec::new(), mentions: Vec::new() }
                    }
                }
            } else {
                textarea {
                    class: "w-full bg-transparent border border-[var(--border)] focus:border-[var(--accent)] rounded px-3 py-2 text-sm text-[var(--text)] font-mono outline-none transition-colors resize-none",
                    style: "height: 18rem;",
                    maxlength: form::RULES_MAX_CHARS as i64,
                    placeholder: crate::i18n::text("Rules new members must accept…", &[]),
                    value: "{rules}",
                    oninput: move |e| { saved.set(false); rules.set(e.value()); },
                }
            }
            div { class: "flex items-center gap-2 mt-1 text-[10px] text-[var(--text-dim)]",
                span { class: "flex-1", {crate::i18n::text("Markdown: **bold**, *italic*, # heading, - list, [link](https://…). Saved with Save.", &[])} }
                span { "{count}/{form::RULES_MAX_CHARS}" }
            }
        }
    }
}

#[component]
fn EmojiSettings(guild_id: Id) -> Element {
    let state = use_app_state();
    let gateway = use_gateway();

    let emojis = use_memo(move || state.read().emojis_of(guild_id).to_vec());
    let mut shortcode = use_signal(String::new);
    let mut pending = use_signal(|| None::<String>);
    let mut error = use_signal(|| None::<String>);
    let mut renaming = use_signal(|| None::<Id>);
    let mut rename_draft = use_signal(String::new);

    let count = emojis().len();
    let full = count >= crate::protocol::MAX_EMOJIS_PER_GUILD;

    let submit = {
        let gateway = gateway.clone();
        move |_| {
            if let Err(why) = form::add_emoji(&gateway, guild_id, &shortcode(), pending()) {
                error.set(Some(why.into()));
                return;
            }
            error.set(None);
            shortcode.set(String::new());
            pending.set(None);
        }
    };

    rsx! {
        div { class: "border-t border-[var(--border)] pt-3",
            div { class: "flex items-center gap-2 mb-1.5",
                div { class: "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] flex-1",
                    {crate::i18n::text("Custom emoji", &[])}
                }
                div { class: "text-[10px] text-[var(--text-dim)]",
                    "{count}/{crate::protocol::MAX_EMOJIS_PER_GUILD}"
                }
            }
            div { class: "text-[10px] text-[var(--text-dim)] mb-2",
                {crate::i18n::text("Members of this guild type :name: to use them. PNG, JPEG, GIF or WebP, up to 256 KB.", &[])}
            }

            if !full {
                div { class: "flex items-center gap-2 mb-2",
                    label {
                        class: "shrink-0 w-8 h-8 rounded border border-dashed border-[var(--border)] flex items-center justify-center cursor-pointer text-[var(--text-muted)] hover:border-[var(--accent)] hover:text-[var(--accent-strong)] transition-colors",
                        title: crate::i18n::text("Choose an image", &[]),
                        if let Some(img) = pending() {
                            img { src: "{img}", style: "max-height:100%;max-width:100%;" }
                        } else {
                            span { class: "text-sm leading-none", "+" }
                        }
                        input {
                            r#type: "file",
                            accept: "image/*",
                            class: "hidden",
                            onchange: move |evt: FormEvent| {
                                let files = evt.files();
                                spawn(async move {
                                    let Some(file) = files.into_iter().next() else { return };
                                    match file.read_bytes().await {
                                        Ok(bytes) => match form::emoji_image(&bytes, file.content_type()) {
                                            Ok(image) => {
                                                error.set(None);
                                                pending.set(Some(image));
                                            }
                                            Err(why) => error.set(Some(why.into())),
                                        },
                                        Err(_) => error.set(Some("Couldn't read that file.".into())),
                                    }
                                });
                            },
                        }
                    }
                    input {
                        class: "flex-1 bg-transparent border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--text)] focus:outline-none focus:border-[var(--accent)]",
                        placeholder: crate::i18n::text("name", &[]),
                        maxlength: crate::protocol::MAX_SHORTCODE_LEN as i64,
                        value: "{shortcode}",
                        oninput: move |e| shortcode.set(e.value()),
                    }
                    button {
                        class: "dxf-cta dxf-btn-sm",
                        disabled: pending().is_none() || shortcode().trim().is_empty(),
                        onclick: submit,
                        {crate::i18n::text("Add", &[])}
                    }
                }
            } else {
                div { class: "text-[10px] text-[var(--warn)] mb-2",
                    {crate::i18n::text("This guild has reached the emoji limit. Remove one to add another.", &[])}
                }
            }
            if let Some(e) = error() {
                div { class: "text-[10px] text-[var(--danger)] mb-2", {crate::i18n::message(&(e).to_string())} }
            }

            if emojis().is_empty() {
                div { class: "text-xs text-[var(--text-dim)]", {crate::i18n::text("No custom emoji yet.", &[])} }
            }
            for e in emojis().iter().cloned() {
                {
                    let url = crate::image_assets::cached_uri(&state.read().emoji_images, &e.image).unwrap_or_default();
                    let gw_del = gateway.clone();
                    let gw_ren = gateway.clone();
                    let id = e.id;
                    let code = e.shortcode.clone();
                    let is_renaming = renaming() == Some(id);
                    let adder = state.read().display_name(&e.added_by);
                    let provenance = provenance(&e.added_by, &adder, e.created_ms);
                    rsx! {
                        div { key: "{e.id}", class: "flex items-center gap-2 py-1",
                            if url.is_empty() {
                                div { class: "w-6 h-6 rounded bg-[var(--bg2)] shrink-0" }
                            } else {
                                img { src: "{url}", style: "height:1.5rem;width:auto;", alt: ":{code}:" }
                            }
                            if is_renaming {
                                input {
                                    class: "flex-1 bg-transparent border border-[var(--border)] rounded px-2 py-0.5 text-xs text-[var(--text)] focus:outline-none focus:border-[var(--accent)]",
                                    maxlength: crate::protocol::MAX_SHORTCODE_LEN as i64,
                                    value: "{rename_draft}",
                                    oninput: move |ev| rename_draft.set(ev.value()),
                                }
                                button {
                                    class: "dxf-cta dxf-btn-sm",
                                    onclick: move |_| {
                                        if form::rename_emoji(&gw_ren, guild_id, id, &rename_draft()) {
                                            renaming.set(None);
                                        }
                                    },
                                    {crate::i18n::text("Save", &[])}
                                }
                            } else {
                                div { class: "flex-1 min-w-0",
                                    div { class: "text-xs text-[var(--text)] font-mono truncate", ":{code}:" }
                                    if let Some(line) = provenance {
                                        div {
                                            class: "text-[10px] text-[var(--text-dim)] truncate",
                                            title: "{e.added_by}",
                                            "{line}"
                                        }
                                    }
                                }
                                button {
                                    class: "text-[10px] uppercase tracking-wider text-[var(--text-dim)] hover:text-[var(--text)] transition-colors",
                                    onclick: move |_| {
                                        rename_draft.set(code.clone());
                                        renaming.set(Some(id));
                                    },
                                    {crate::i18n::text("Rename", &[])}
                                }
                            }
                            button {
                                class: "text-[10px] uppercase tracking-wider text-[var(--text-dim)] hover:text-[var(--danger)] transition-colors",
                                onclick: move |_| gw_del.send(ClientMessage::DeleteGuildEmoji {
                                    guild_id,
                                    emoji_id: id,
                                }),
                                {crate::i18n::text("Remove", &[])}
                            }
                        }
                    }
                }
            }
        }
    }
}
