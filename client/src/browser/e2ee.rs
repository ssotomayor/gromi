//! The native key provider is LiveKit's. A page has no room to key until calls
//! arrive (#731), so a key is only held in `AppState` there.

pub fn apply_key(_key: &[u8; crate::mediakey::KEY_LEN], _epoch: u32) {}

pub fn clear_key() {}

pub fn enabled() -> bool {
    true
}

pub fn current_key() -> Option<String> {
    None
}
