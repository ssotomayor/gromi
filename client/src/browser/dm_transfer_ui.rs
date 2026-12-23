//! A direct transfer is a QUIC connection between two devices, which a page cannot
//! open (#731): an offer is shown as what it is, with nothing to accept.

use dioxus::prelude::*;

use crate::{dm_transfer::Invitation, nostr::service::NostrTx, protocol::Id, state::AppState};

#[derive(Clone, Copy)]
pub(super) struct Transfers;

/// Provides nothing, so the composer finds no `Transfers` and offers no direct send.
pub(super) fn provide() {}

pub(super) fn pick(_transfers: Transfers, _channel: Id, _nostr: NostrTx, _state: Signal<AppState>) {
}

#[component]
pub(super) fn TransferStatus(channel: Id) -> Element {
    rsx! {}
}

#[component]
pub(super) fn TransferOffer(channel: Id, content: String, mine: bool) -> Element {
    let Some(invite) = Invitation::from_message(&content) else {
        return rsx! {};
    };
    let size = invite.offer.bytes.div_ceil(1024);
    rsx! {
        div { class: "dxf-file-card",
            div { class: "dxf-file-info",
                div { class: "dxf-file-name", "{invite.name}" }
                div { class: "dxf-file-meta", "{size} KiB · " {crate::i18n::text("Direct file transfer", &[])} }
            }
            if !mine {
                span { class: "dxf-file-meta", {crate::i18n::text("Open the desktop app to accept", &[])} }
            }
        }
    }
}
