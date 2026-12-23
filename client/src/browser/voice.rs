//! A page has no native voice engine: calls arrive with the JS room (#731).

pub(crate) use crate::voice_cmd::SAMPLE_RATE;
#[cfg(feature = "ui")]
pub use crate::voice_cmd::use_voice_tx;
pub use crate::voice_cmd::{
    VoiceCmd, VoiceTx, meter_pct_to_peak, peak_to_db_label, peak_to_meter_pct,
};

/// Stream volume is the JS room's to apply; nothing native plays here.
#[derive(Clone)]
pub(crate) struct StreamPlaybackControls;

impl StreamPlaybackControls {
    pub(crate) fn apply(&self, _gains: &[(String, f32)]) {}
}

/// Calibration is saved per native capture device, which a page cannot name.
pub(crate) fn microphone_context(
    _state: &crate::state::AppState,
) -> Result<crate::mic_profile::Context, String> {
    Err("A browser has no calibrated microphone.".into())
}

/// Joining says why nothing happens; every other command has no call to act on.
#[cfg(feature = "ui")]
pub fn spawn_voice_service(
    mut state: crate::store::Store<crate::state::AppState>,
) -> tokio::sync::mpsc::UnboundedSender<VoiceCmd> {
    use crate::store::prelude::*;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dioxus::prelude::provide_context(StreamPlaybackControls);
    crate::service_task::spawn(async move {
        while let Some(command) = rx.recv().await {
            if matches!(command, VoiceCmd::Connect { .. }) {
                state.write().error_toast =
                    Some("Voice is not available in the browser yet.".into());
            }
        }
    });
    tx
}

#[cfg(feature = "ui")]
pub mod mic_test {
    use dioxus::prelude::*;

    #[component]
    pub fn MicrophoneTestPanel(exclusive: Signal<bool>) -> Element {
        rsx! {}
    }
}
