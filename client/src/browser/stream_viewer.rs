//! A stream pops out into a second native window, which a page does not have.

use dioxus::prelude::*;

use crate::state::AppState;

#[derive(Clone, Copy)]
pub(super) struct Popouts {
    pub open: EventHandler<String>,
}

pub(super) fn use_popouts(mut state: Signal<AppState>) -> Popouts {
    Popouts {
        open: use_callback(move |_: String| {
            state.write().error_toast =
                Some("A stream opens in its own window only in the desktop app.".into());
        }),
    }
}
