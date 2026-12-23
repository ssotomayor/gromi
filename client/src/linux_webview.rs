//! What WebKitGTK needs before our page loads. It ships WebRTC switched off and
//! refuses every permission request nobody answers, and wry does neither for it (#730).

use crate::platform::wry::{WebView, WebViewExtUnix};
use webkit2gtk::glib::prelude::*;
use webkit2gtk::{
    DeviceInfoPermissionRequest, PermissionRequestExt, SettingsExt, UserMediaPermissionRequest,
    WebViewExt,
};

/// Set to `0` to leave WebKitGTK as it ships, should its WebRTC take the window down.
pub const WEBRTC_VAR: &str = "GROMI_WEBKIT_WEBRTC";

pub(crate) fn wanted(value: Option<&str>) -> bool {
    !matches!(value, Some("0" | "off" | "false" | "no"))
}

/// The main window and the stream window: both hold a LiveKit room (trap 10).
/// Never an activity's window, which switches the same settings off (trap 35).
pub(crate) fn configure(webview: &WebView) {
    let on = wanted(std::env::var(WEBRTC_VAR).ok().as_deref());
    let page = webview.webview();
    match page.settings() {
        Some(settings) => {
            settings.set_enable_webrtc(on);
            settings.set_enable_media_stream(on);
            tracing::info!(
                asked = on,
                webrtc = settings.enables_webrtc(),
                media_stream = settings.enables_media_stream(),
                "webkit: WebRTC settings applied"
            );
        }
        None => tracing::warn!("webkit: the webview has no settings to change"),
    }
    if !on {
        return;
    }
    // Only our page runs here and it embeds no frame, so the asker is always us.
    page.connect_permission_request(|_, request| {
        let ours = request.is::<UserMediaPermissionRequest>()
            || request.is::<DeviceInfoPermissionRequest>();
        if ours {
            request.allow();
        }
        ours
    });
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn webrtc_is_on_unless_it_is_switched_off_by_name() {
        assert!(wanted(None));
        assert!(wanted(Some("1")));
        assert!(wanted(Some("")));
        for off in ["0", "off", "false", "no"] {
            assert!(!wanted(Some(off)), "{off}");
        }
    }
}
