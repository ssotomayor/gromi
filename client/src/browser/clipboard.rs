//! The page's clipboard. Writing needs the click that asked for it, so `copy_text`
//! is called from the handler itself; reading is the browser's own paste.

pub fn copy_text(text: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    // The promise settles after this returns; a refusal is the browser's to show.
    let _ = window.navigator().clipboard().write_text(text);
    true
}

pub fn read() -> Result<serde_json::Value, String> {
    Err("Paste with the browser's own shortcut.".into())
}
