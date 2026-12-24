//! A stream pops out into a second native window, which a page does not have, so every
//! watched stream is inline.

use dioxus::prelude::*;

use crate::state::AppState;

#[derive(Clone, Copy)]
pub(super) struct Popouts {
    pub open: EventHandler<String>,
}

pub(super) fn use_popouts(mut state: Signal<AppState>) -> Popouts {
    super::screenshare::use_watching_report(state);
    // The screen room subscribes only to what this names; nothing else here does.
    use_effect(move || {
        let inline: Vec<String> = state.read().screen_viewing.inline().cloned().collect();
        let _eval = document::eval(&format!(
            "if (window.dxScreen) {{ window.dxScreen.setInlineScreens({}); }}",
            serde_json::to_string(&inline).unwrap_or_else(|_| "[]".into()),
        ));
    });
    Popouts {
        open: use_callback(move |_: String| {
            state.write().error_toast =
                Some("A stream opens in its own window only in the desktop app.".into());
        }),
    }
}
