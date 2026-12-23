//! Desktop signs in through a loopback listener, which a page cannot open; the
//! browser's own redirect flow is not built (#731), so Drive backup is not offered.

pub use crate::drive::Session;

pub fn available() -> bool {
    false
}

pub async fn sign_in(_done_page: String) -> Result<Session, String> {
    Err("Google Drive backup is not available in the browser yet.".into())
}
