use dioxus::prelude::*;

use super::icons;
use crate::dm_spam::Suspicion;
use crate::nostr::service::{NostrCmd, NostrTx};
use crate::state::{AppState, DmChoice, DmInfo, DmStanding, use_app_state};

pub(super) fn attachment_label(content: &str) -> Option<String> {
    match content {
        crate::nostr::nip17::FILE_PLACEHOLDER => Some(crate::i18n::text("File", &[])),
        crate::nostr::nip17::IMAGE_PLACEHOLDER => Some(crate::i18n::text("📎 image", &[])),
        _ => None,
    }
}

#[derive(Clone, PartialEq)]
struct Row {
    dm: DmInfo,
    name: String,
    preview: Option<String>,
    suspicion: Option<Suspicion>,
}

fn rows(s: &AppState, standing: DmStanding) -> Vec<Row> {
    s.dms_by_recency(standing)
        .into_iter()
        .map(|dm| Row {
            name: s.display_name(&dm.other_pubkey),
            preview: s.dm_last_message(dm.channel_id).map(|m| {
                attachment_label(&m.content).unwrap_or_else(|| {
                    super::markup::plain(crate::dm_transfer::Invitation::display_text(&m.content))
                })
            }),
            suspicion: s.dm_suspicion(&dm.other_pubkey),
            dm,
        })
        .collect()
}

/// Conversations from keys we share nothing with (#311). Opening one marks it
/// read but accepts nothing; replying, or Accept, does.
#[component]
pub fn RequestList(#[props(default)] on_open: Option<EventHandler<()>>) -> Element {
    let state = use_app_state();
    let rows = rows(&state.read(), DmStanding::Request);
    rsx! {
        if rows.is_empty() {
            p { class: "dxf-dmq-note",
                {crate::i18n::text("No requests. Messages from people you share no server with, and have not added, wait here.", &[])}
            }
        }
        for row in rows {
            div { key: "rq-{row.dm.channel_id}", class: "dxf-dmq-item",
                Opener { row: row.clone(), on_open }
                RequestActions { peer: row.dm.other_pubkey }
            }
        }
    }
}

/// Requests and Spam above the conversations, each shut until asked for.
#[component]
pub fn RequestFolders(on_open: EventHandler<()>) -> Element {
    let state = use_app_state();
    let open = use_signal(|| false);
    let count = state.read().dm_count(DmStanding::Request);
    rsx! {
        Folder { label: crate::i18n::text("Requests", &[]), icon: icons::MAIL, count, open, fresh: true,
            RequestList { on_open }
        }
        SpamFolder { on_open }
    }
}

#[component]
pub fn SpamFolder(#[props(default)] on_open: Option<EventHandler<()>>) -> Element {
    let mut state = use_app_state();
    let settings = use_context::<Signal<crate::settings::ClientSettings>>();
    let open = use_signal(|| false);
    // Deleting is not undoable, so the first click only arms.
    let mut asking = use_signal(|| false);
    let snapshot = state.read();
    let count = snapshot.dm_count(DmStanding::Spam);
    let rows = if open() {
        rows(&snapshot, DmStanding::Spam)
    } else {
        Vec::new()
    };
    drop(snapshot);
    rsx! {
        Folder { label: crate::i18n::text("Spam", &[]), icon: icons::ALERT, count, open, fresh: false,
            p { class: "dxf-dmq-note",
                {crate::i18n::text("Strangers whose link hides where it goes, or who sent you the same text as others. They never notify you, and links here do not open.", &[])}
            }
            if !rows.is_empty() {
                button {
                    class: if asking() { "dxf-btn-danger dxf-btn-sm dxf-dmq-clear" } else { "dxf-btn-quiet dxf-btn-sm dxf-dmq-clear" },
                    title: crate::i18n::text("Delete these conversations on this machine. The relays keep their copy.", &[]),
                    onmouseleave: move |_| asking.set(false),
                    onclick: move |_| {
                        if asking() {
                            crate::state::forget_dm_spam(state, settings);
                        }
                        asking.toggle();
                    },
                    if asking() { {crate::i18n::text("Delete all {0}?", &[count.to_string()])} } else { {crate::i18n::text("Delete all spam", &[])} }
                }
            }
            for row in rows {
                div { key: "sp-{row.dm.channel_id}", class: "dxf-dmq-item dxf-dmq-spam",
                    Opener { row: row.clone(), on_open }
                    div { class: "dxf-dmq-foot",
                        span { class: "dxf-dmq-why", {why(row.suspicion)} }
                        button {
                            class: "dxf-btn-quiet dxf-btn-sm",
                            title: crate::i18n::text("Move this conversation back to your requests.", &[]),
                            onclick: { let peer = row.dm.other_pubkey; move |_| state.write().choose_dm(&peer, Some(DmChoice::NotSpam)) },
                            {crate::i18n::text("Not spam", &[])}
                        }
                    }
                }
            }
        }
    }
}

/// The public mute list, where a block is undone.
#[component]
pub fn BlockedFolder() -> Element {
    let state = use_app_state();
    let nostr = use_context::<NostrTx>();
    let open = use_signal(|| false);
    let snapshot = state.read();
    let mut blocked: Vec<(String, String)> = snapshot
        .mutes
        .pubkeys()
        .map(|peer| (peer.to_owned(), snapshot.display_name(peer)))
        .collect();
    drop(snapshot);
    blocked.sort();
    blocked.dedup();
    let count = blocked.len();
    rsx! {
        Folder { label: crate::i18n::text("Blocked", &[]), icon: icons::USER_X, count, open, fresh: false,
            for (peer, name) in blocked {
                div { key: "bl-{peer}", class: "dxf-dmq-blocked", title: "{peer}",
                    crate::features::profiles::Avatar {
                        pubkey: peer.clone(),
                        name: name.clone(),
                        size: "w-6 h-6",
                        text: "text-[10px]",
                    }
                    span { class: "dxf-dmq-name", "{name}" }
                    button {
                        class: "dxf-btn-quiet dxf-btn-sm",
                        onclick: { let nostr = nostr.clone(); move |_| nostr.send(NostrCmd::SetMute { peer: peer.clone(), mute: false }) },
                        {crate::i18n::text("Unblock", &[])}
                    }
                }
            }
        }
    }
}

/// `fresh` is a count worth noticing; an empty folder is not drawn at all.
#[component]
fn Folder(
    label: String,
    icon: &'static str,
    count: usize,
    open: Signal<bool>,
    fresh: bool,
    children: Element,
) -> Element {
    if count == 0 {
        return rsx! {};
    }
    rsx! {
        div { class: "dxf-dmq-folder",
            button {
                class: "dxf-dmq-head",
                aria_expanded: if open() { "true" } else { "false" },
                onclick: move |_| open.toggle(),
                span { class: "dxf-ico dxf-ico-sm", aria_hidden: "true", dangerous_inner_html: icon }
                span { class: "dxf-dmq-label", "{label}" }
                span { class: if fresh { "dxf-dmq-count dxf-dmq-fresh" } else { "dxf-dmq-count" }, "{count}" }
                span { class: "dxf-ico dxf-ico-sm", aria_hidden: "true",
                    dangerous_inner_html: if open() { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }
                }
            }
            if open() {
                div { class: "dxf-dmq-body", {children} }
            }
        }
    }
}

#[component]
fn Opener(row: Row, on_open: Option<EventHandler<()>>) -> Element {
    let mut state = use_app_state();
    let cid = row.dm.channel_id;
    let active = state.read().selected_channel == Some(cid);
    rsx! {
        button {
            class: "dxf-dmq-open",
            aria_current: active.then_some("true"),
            onclick: move |_| {
                let mut s = state.write();
                s.dm_mode = true;
                s.selected_channel = Some(cid);
                s.mark_dm_read(cid);
                drop(s);
                if let Some(on_open) = on_open { on_open.call(()); }
            },
            crate::features::profiles::Avatar {
                pubkey: row.dm.other_pubkey.clone(),
                name: row.name.clone(),
                size: "w-[34px] h-[34px]",
                text: "text-xs",
            }
            span { class: "dxf-dmq-text",
                span { class: "dxf-dmq-name", "{row.name}" }
                if let Some(preview) = row.preview {
                    span { class: "dxf-dmq-preview", "{preview}" }
                }
            }
        }
    }
}

fn why(suspicion: Option<Suspicion>) -> String {
    crate::i18n::label(match suspicion {
        Some(Suspicion::HiddenLink) => "Hidden link",
        Some(Suspicion::Repeated) => "Same text as others",
        None => "Marked by you",
    })
    .to_owned()
}

#[component]
pub fn RequestActions(peer: String) -> Element {
    let mut state = use_app_state();
    let accept = peer.clone();
    let spam = peer.clone();
    rsx! {
        div { class: "dxf-dmq-actions",
            button {
                class: "dxf-btn-quiet dxf-btn-sm dxf-dmq-accept",
                title: crate::i18n::text("Move this conversation to your messages.", &[]),
                onclick: move |_| state.write().accept_dm(&accept),
                {crate::i18n::text("Accept", &[])}
            }
            button {
                class: "dxf-btn-quiet dxf-btn-sm",
                title: crate::i18n::text("Move this conversation to Spam on this machine. Nobody is told.", &[]),
                onclick: move |_| state.write().mark_dm_spam(&spam),
                {crate::i18n::text("Spam", &[])}
            }
            BlockButton { peer }
        }
    }
}

#[component]
fn BlockButton(peer: String) -> Element {
    let nostr = use_context::<NostrTx>();
    rsx! {
        button {
            class: "dxf-btn-quiet dxf-btn-sm dxf-dmq-block",
            title: crate::i18n::text("Mute this key in your public Nostr mute list. Its messages are dropped.", &[]),
            onclick: move |_| nostr.send(NostrCmd::SetMute { peer: peer.clone(), mute: true }),
            {crate::i18n::text("Block", &[])}
        }
    }
}

/// Over an open conversation: what a stranger's offers, and why no link opens in Spam.
#[component]
pub fn StrangerBar(peer: String) -> Element {
    let mut state = use_app_state();
    let snapshot = state.read();
    let standing = snapshot.dm_standing(&peer);
    let suspicion = snapshot.dm_suspicion(&peer);
    drop(snapshot);
    let rescued = peer.clone();
    match standing {
        DmStanding::Request => rsx! {
            div { class: "dxf-dmq-bar",
                p { {crate::i18n::text("You do not know this person. Replying accepts the conversation.", &[])} }
                RequestActions { peer }
            }
        },
        DmStanding::Spam => rsx! {
            div { class: "dxf-dmq-bar dxf-dmq-bar-spam",
                p {
                    strong { {why(suspicion)} }
                    " · "
                    {crate::i18n::text("This conversation is in Spam, so its links do not open.", &[])}
                }
                div { class: "dxf-dmq-actions",
                    button {
                        class: "dxf-btn-quiet dxf-btn-sm",
                        title: crate::i18n::text("Move this conversation back to your requests.", &[]),
                        onclick: move |_| state.write().choose_dm(&rescued, Some(DmChoice::NotSpam)),
                        {crate::i18n::text("Not spam", &[])}
                    }
                    BlockButton { peer }
                }
            }
        },
        DmStanding::Inbox | DmStanding::Blocked => rsx! {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAMMER: &str = "spammer";

    fn stranger(s: &mut AppState, peer: &str) {
        s.dms.push(DmInfo {
            channel_id: crate::nostr::nip17::conversation_id(peer),
            other_pubkey: peer.into(),
        });
    }

    fn panel() -> Element {
        let state = use_signal(|| {
            let mut s = AppState::empty();
            stranger(&mut s, SPAMMER);
            stranger(&mut s, "someone");
            s.dm_strangers.hear(SPAMMER, "look https://u.to/tjLkHG");
            s
        });
        provide_context(state);
        use_context_provider(|| Signal::new(crate::settings::ClientSettings::default()));
        use_context_provider(NostrTx::test_channel);
        rsx! {
            RequestFolders { on_open: |_| {} }
            BlockedFolder {}
            StrangerBar { peer: SPAMMER }
            StrangerBar { peer: "someone" }
        }
    }

    #[test]
    fn a_spammer_has_a_folder_of_its_own_and_an_empty_one_is_not_drawn() {
        use dioxus::core::Mutation;
        let mut dom = VirtualDom::new(panel);
        let texts: Vec<String> = dom
            .rebuild_to_vec()
            .edits
            .into_iter()
            .filter_map(|edit| match edit {
                Mutation::CreateTextNode { value, .. } | Mutation::SetText { value, .. } => {
                    Some(value)
                }
                _ => None,
            })
            .collect();
        let shown = |text: &str| texts.iter().filter(|t| *t == text).count();
        assert_eq!(shown("Requests"), 1, "{texts:?}");
        assert_eq!(shown("Hidden link"), 1, "{texts:?}");
        assert_eq!(shown("Not spam"), 1, "{texts:?}");
        assert_eq!(shown("Accept"), 1, "{texts:?}");
        assert_eq!(shown("Blocked"), 0, "{texts:?}");
    }
}
