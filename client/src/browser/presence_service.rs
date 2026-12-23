//! A page sees no process table and binds no socket, so it reports no game.

use dioxus::prelude::*;

#[component]
pub fn PresenceService() -> Element {
    rsx! {}
}
