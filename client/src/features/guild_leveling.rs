//! The guild settings section for experience: what earns it, where, and what
//! the results are called.
//!
//! Its own file because the dialog that holds it is already long, and its own
//! *component* rather than its own dialog because everything in there saves
//! through one button — so the draft lives in the parent and this only edits it.

use dioxus::prelude::*;

use super::form_kit::{Card, ChoiceOption, Choices, Stepper, Switch, icon};
use crate::protocol::{Channel, ChannelKind, Id, LevelUpPost, Leveling};
use crate::state::use_app_state;

/// Channel chips shown before "+ N more".
const CHIPS_SHOWN: usize = 12;

/// `draft` is the parent's, so the dialog's one Save sees every edit made here.
#[component]
pub fn LevelingEditor(guild_id: Id, draft: Signal<Leveling>) -> Element {
    let enabled = draft.read().enabled;

    rsx! {
        div { class: "dxf-kit-card",
            Switch {
                label: crate::i18n::text("Members earn experience here", &[]),
                help: crate::i18n::text("Turn off to pause levels and ranks. Nobody loses what they've earned.", &[]),
                icon_svg: super::icons::AWARD,
                on: enabled,
                onchange: move |on| draft.write().enabled = on,
            }
        }
        if enabled {
            EarnedBy { draft }
            EarnedIn { guild_id, draft }
            TierEditor { draft, guild_id }
            LevelUpEditor { guild_id, draft }
        }
    }
}

#[component]
fn EarnedBy(draft: Signal<Leveling>) -> Element {
    let d = draft.read().clone();
    let xp = crate::i18n::text("xp", &[]);
    let max = u64::from(crate::protocol::MAX_XP_PER_ACTION);
    rsx! {
        Card { icon_svg: super::icons::SPARKLES, title: crate::i18n::text("Earned by", &[]),
            div { class: "dxf-gs-earn",
                AmountRow { label: crate::i18n::text("Sending a message", &[]), value: d.per_message, max, suffix: xp.clone(),
                    onset: move |v| draft.write().per_message = v }
                AmountRow { label: crate::i18n::text("Adding a reaction", &[]), value: d.per_reaction, max, suffix: xp.clone(),
                    onset: move |v| draft.write().per_reaction = v }
                AmountRow { label: crate::i18n::text("Each minute in voice", &[]), value: d.per_voice_minute, max, suffix: xp.clone(),
                    onset: move |v| draft.write().per_voice_minute = v }
                AmountRow {
                    label: crate::i18n::text("Cooldown between awards", &[]),
                    value: d.cooldown_secs,
                    max: u64::from(crate::protocol::MAX_XP_COOLDOWN),
                    suffix: crate::i18n::text("seconds", &[]),
                    onset: move |v| draft.write().cooldown_secs = v,
                }
            }
            p { class: "dxf-kit-help",
                {crate::i18n::text("Zero pays out every time. Voice ignores this — a minute is already the gap.", &[])}
            }
        }
    }
}

#[component]
fn AmountRow(
    #[props(into)] label: String,
    value: u32,
    max: u64,
    #[props(into)] suffix: String,
    onset: EventHandler<u32>,
) -> Element {
    rsx! {
        div { class: "dxf-gs-row",
            span { class: "dxf-kit-label dxf-gs-grow", "{label}" }
            Stepper {
                value: u64::from(value),
                min: 0,
                max,
                label: label.clone(),
                suffix,
                onset: move |v: u64| onset.call(u32::try_from(v).unwrap_or(u32::MAX)),
            }
        }
    }
}

#[component]
fn EarnedIn(guild_id: Id, draft: Signal<Leveling>) -> Element {
    let state = use_app_state();
    let (channels, any_hidden): (Vec<Channel>, bool) =
        crate::guild_settings_form::earning_channels(&state.read(), guild_id);
    let picked = draft.read().channels.clone();
    // "Only these" with none ticked still means every channel: the choice is the
    // card's, the list is the draft's.
    let mut only = use_signal(|| !draft.peek().channels.is_empty());
    let mut all_chips = use_signal(|| false);
    let hidden_more = channels.len().saturating_sub(CHIPS_SHOWN);
    let chips: Vec<Channel> = if all_chips() {
        channels.clone()
    } else {
        channels.iter().take(CHIPS_SHOWN).cloned().collect()
    };

    rsx! {
        Card {
            icon_svg: super::icons::HASH,
            title: crate::i18n::text("Earned in", &[]),
            sub: any_hidden.then(|| crate::i18n::text("Hidden channels never earn.", &[])),
            Choices {
                label: crate::i18n::text("Earned in", &[]),
                options: vec![
                    ChoiceOption {
                        icon: super::icons::GLOBE,
                        title: crate::i18n::text("Every channel", &[]),
                        help: crate::i18n::text("Nothing ticked means every channel earns.", &[]),
                    },
                    ChoiceOption {
                        icon: super::icons::HASH,
                        title: crate::i18n::text("Only these", &[]),
                        help: crate::i18n::text("Only the ticked channels earn.", &[]),
                    },
                ],
                selected: usize::from(only()),
                onpick: move |i: usize| {
                    only.set(i == 1);
                    if i == 0 {
                        draft.write().channels.clear();
                    }
                },
            }
            if only() {
                if channels.is_empty() {
                    p { class: "dxf-kit-help", {crate::i18n::text("No channels yet.", &[])} }
                }
                div { class: "dxf-gs-chips", role: "group", aria_label: crate::i18n::text("Channels that earn", &[]),
                    for c in chips {
                        {
                            let cid = c.id;
                            let on = picked.contains(&cid);
                            let glyph = if matches!(c.kind, ChannelKind::Voice) { "🔊" } else { "#" };
                            rsx! {
                                button {
                                    key: "{cid}",
                                    r#type: "button",
                                    class: "dxf-gs-chip-toggle",
                                    aria_pressed: "{on}",
                                    onclick: move |_| {
                                        let mut d = draft.write();
                                        match d.channels.iter().position(|x| *x == cid) {
                                            Some(i) => { d.channels.remove(i); }
                                            None => d.channels.push(cid),
                                        }
                                    },
                                    span { class: "dxf-gs-dim", "{glyph}" }
                                    "{c.name}"
                                }
                            }
                        }
                    }
                    if hidden_more > 0 && !all_chips() {
                        button {
                            r#type: "button",
                            class: "dxf-gs-chip-toggle dxf-gs-chip-more",
                            onclick: move |_| all_chips.set(true),
                            {crate::i18n::text("+ {0} more", &[hidden_more.to_string()])}
                        }
                    }
                }
            }
        }
    }
}

/// Rows are held in the order they were added and only sorted on save — sorting
/// as someone types turns a half-entered threshold into a jump up the list.
#[component]
fn TierEditor(draft: Signal<Leveling>, guild_id: Id) -> Element {
    let tiers = draft.read().tiers.clone();
    let full = tiers.len() >= crate::protocol::MAX_TIERS;
    let mut ladder: Vec<_> = tiers
        .iter()
        .filter(|t| !t.name.trim().is_empty())
        .cloned()
        .collect();
    ladder.sort_by_key(|t| t.xp);

    rsx! {
        Card {
            icon_svg: super::icons::CROWN,
            title: crate::i18n::text("Rank names", &[]),
            sub: crate::i18n::text("A member wears the highest rank they have reached. Rows are sorted by threshold when you save, and one without a name is dropped.", &[]),
            tail: rsx! { super::form_kit::Meter { n: tiers.len(), max: crate::protocol::MAX_TIERS } },
            if !ladder.is_empty() {
                div { class: "dxf-gs-ladder", role: "img", aria_label: crate::i18n::text("Ranks in order", &[]),
                    for (i, t) in ladder.iter().enumerate() {
                        span {
                            key: "{i}",
                            class: "dxf-gs-ladder-step",
                            style: t.color.clone().map(|c| format!("background-color: {c};")).unwrap_or_default(),
                            title: "{t.emoji} {t.name} · {t.xp}",
                        }
                    }
                }
            }
            if tiers.is_empty() {
                p { class: "dxf-kit-help", {crate::i18n::text("No names yet — members show as Lv1, Lv2 and so on.", &[])} }
            }
            ol { class: "dxf-gs-tiers",
                for (i, t) in tiers.iter().cloned().enumerate() {
                    li { key: "{i}", class: "dxf-gs-tier",
                        span { class: "dxf-gs-tier-n dxf-kit-mono", "{i + 1}" }
                        input {
                            class: "dxf-input dxf-kit-mono dxf-gs-tier-xp",
                            r#type: "number",
                            min: "0",
                            aria_label: crate::i18n::text("XP to reach rank {0}", &[(i + 1).to_string()]),
                            value: "{t.xp}",
                            oninput: move |e| {
                                let v = e.value().trim().parse::<u64>().unwrap_or(0);
                                if let Some(row) = draft.write().tiers.get_mut(i) {
                                    row.xp = v;
                                }
                            },
                        }
                        span { class: "dxf-gs-dim", {crate::i18n::text("xp", &[])} }
                        input {
                            class: "dxf-input dxf-gs-grow",
                            aria_label: crate::i18n::text("Name of rank {0}", &[(i + 1).to_string()]),
                            placeholder: crate::i18n::text("Rank name", &[]),
                            maxlength: crate::protocol::MAX_TIER_NAME as i64,
                            value: "{t.name}",
                            oninput: move |e| {
                                let v = e.value();
                                if let Some(row) = draft.write().tiers.get_mut(i) {
                                    row.name = v;
                                }
                            },
                        }
                        div { class: "dxf-gs-tier-emoji",
                            crate::features::channels::TopicEmojiPicker {
                                guild_id,
                                current: Some(t.emoji.clone()),
                                title: crate::i18n::text("Emoji shown beside this rank's members", &[]),
                                on_pick: move |emoji: String| {
                                    if let Some(row) = draft.write().tiers.get_mut(i) {
                                        row.emoji = emoji;
                                    }
                                },
                            }
                        }
                        label { class: "dxf-gs-colour dxf-gs-colour-sm", style: t.color.clone().map(|c| format!("background-color: {c};")).unwrap_or_default(),
                            input {
                                r#type: "color",
                                class: "dxf-kit-file",
                                aria_label: crate::i18n::text("Colour of rank {0}", &[(i + 1).to_string()]),
                                // The picker needs a starting value; the rank has none until one is picked.
                                value: "{t.color.clone().unwrap_or_else(|| \"#e0a06a\".into())}",
                                oninput: move |e| {
                                    let v = e.value();
                                    if let Some(row) = draft.write().tiers.get_mut(i) {
                                        row.color = Some(v);
                                    }
                                },
                            }
                        }
                        button {
                            r#type: "button",
                            class: "dxf-kit-icon-btn dxf-gs-tier-remove",
                            aria_label: crate::i18n::text("Remove rank {0}", &[(i + 1).to_string()]),
                            title: crate::i18n::text("Remove", &[]),
                            onclick: move |_| {
                                let mut d = draft.write();
                                if i < d.tiers.len() {
                                    d.tiers.remove(i);
                                }
                            },
                            {icon(super::icons::TRASH)}
                        }
                    }
                }
            }
            if !full {
                button {
                    r#type: "button",
                    class: "dxf-btn-quiet dxf-btn-sm dxf-gs-self-start",
                    onclick: move |_| {
                        let next = crate::guild_settings_form::next_tier(&draft.read().tiers);
                        draft.write().tiers.push(next);
                    },
                    {crate::i18n::text("+ Rank", &[])}
                }
            }
        }
    }
}

/// Only the earning list's text channels can take a post.
#[component]
fn LevelUpEditor(guild_id: Id, draft: Signal<Leveling>) -> Element {
    let state = use_app_state();
    let (channels, _) = crate::guild_settings_form::earning_channels(&state.read(), guild_id);
    let post = draft.read().level_up_post;
    let chosen = match post {
        LevelUpPost::Off => "off".to_string(),
        LevelUpPost::Earned => "earned".to_string(),
        LevelUpPost::Channel(id) => id.to_string(),
    };
    let words = ["{user}", "{level}", "{rank}", "{rankEmoji}"].map(String::from);
    let template = draft.read().level_up_message.clone();
    let me = {
        let s = state.read();
        s.identity
            .as_ref()
            .map(|i| s.display_name(&i.pubkey))
            .unwrap_or_default()
    };
    let preview = crate::guild_settings_form::level_up_preview(&draft.read(), &me);

    rsx! {
        Card {
            icon_svg: super::icons::BELL,
            title: crate::i18n::text("Level-up announcement", &[]),
            sub: (!draft.read().tiers.is_empty()).then(|| crate::i18n::text("With ranks, a post goes out only when someone reaches a new rank, and the level is that rank's number.", &[])),
            div { class: "dxf-kit-field",
                label { class: "dxf-kit-label", r#for: "dxf-gs-levelup-where", {crate::i18n::text("Where", &[])} }
                select {
                    id: "dxf-gs-levelup-where",
                    class: "dxf-input",
                    value: chosen,
                    onchange: move |e| {
                        draft.write().level_up_post = match e.value().as_str() {
                            "off" => LevelUpPost::Off,
                            "earned" => LevelUpPost::Earned,
                            id => id.parse().map(LevelUpPost::Channel).unwrap_or_default(),
                        };
                    },
                    option { value: "off", selected: post == LevelUpPost::Off, {crate::i18n::text("Don't announce", &[])} }
                    option { value: "earned", selected: post == LevelUpPost::Earned, {crate::i18n::text("Where it was earned", &[])} }
                    // The select's `value` is set before looped options exist, so it alone reopens on "off".
                    for c in channels.iter().filter(|c| c.kind == ChannelKind::Text) {
                        option { key: "{c.id}", value: "{c.id}", selected: post == LevelUpPost::Channel(c.id), "# {c.name}" }
                    }
                }
            }
            if post != LevelUpPost::Off {
                div { class: "dxf-kit-field",
                    label { class: "dxf-kit-label", r#for: "dxf-gs-levelup-text", {crate::i18n::text("Message", &[])} }
                    input {
                        id: "dxf-gs-levelup-text",
                        class: "dxf-input",
                        placeholder: crate::protocol::DEFAULT_LEVEL_UP_MESSAGE,
                        maxlength: crate::protocol::MAX_LEVEL_UP_MESSAGE as i64,
                        value: "{template}",
                        oninput: move |e| draft.write().level_up_message = e.value(),
                    }
                    div { class: "dxf-gs-row dxf-gs-tokens",
                        span { class: "dxf-kit-help", {crate::i18n::text("Insert", &[])} }
                        for w in words.iter().cloned() {
                            button {
                                key: "{w}",
                                r#type: "button",
                                class: "dxf-gs-token dxf-kit-mono",
                                aria_label: crate::i18n::text("Insert {0}", std::slice::from_ref(&w)),
                                onclick: move |_| {
                                    let mut d = draft.write();
                                    if d.level_up_message.is_empty() {
                                        d.level_up_message = crate::protocol::DEFAULT_LEVEL_UP_MESSAGE.to_string();
                                    }
                                    if !d.level_up_message.ends_with(' ') {
                                        d.level_up_message.push(' ');
                                    }
                                    d.level_up_message.push_str(&w);
                                },
                                "{w}"
                            }
                        }
                    }
                    p { class: "dxf-kit-help",
                        {crate::i18n::text("{0} mentions the person, {1} is their new level, {2} their rank and {3} its emoji.", &words)}
                        if post == LevelUpPost::Earned {
                            " "
                            {crate::i18n::text("A minute in voice posts in the first text channel.", &[])}
                        }
                    }
                }
                div { class: "dxf-gs-preview",
                    span { class: "dxf-kit-overline", {crate::i18n::text("Preview", &[])} }
                    p { class: "dxf-gs-preview-text",
                        crate::features::chat::EmojiText { text: preview, guild_id: Some(guild_id), compact: true }
                    }
                }
            }
        }
    }
}
