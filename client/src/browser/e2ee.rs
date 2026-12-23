//! The call's key in a page: no native provider, only the two JS rooms, which
//! take it as text (trap 16) and wait for it before they join (trap 29).

use std::cell::RefCell;

thread_local! {
    static ACTIVE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn apply_key(key: &[u8; crate::mediakey::KEY_LEN], _epoch: u32) {
    let hex_key = hex::encode(key);
    if ACTIVE.with(|active| active.replace(Some(hex_key.clone()))) == Some(hex_key.clone()) {
        return;
    }
    tell_rooms(&serde_json::to_string(&hex_key).unwrap_or_else(|_| "null".into()));
}

pub fn clear_key() {
    if ACTIVE.with(|active| active.take()).is_some() {
        tell_rooms("null");
    }
}

fn tell_rooms(key: &str) {
    crate::ports::webview_js(&format!(
        "window.dxScreen?.setE2eeKey({key});window.dxVoice?.setKey({key});"
    ));
}

pub fn enabled() -> bool {
    true
}

pub fn current_key() -> Option<String> {
    ACTIVE.with(|active| active.borrow().clone())
}
