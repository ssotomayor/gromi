use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;

use crate::protocol::{ClientMessage, IceServer};
use crate::voice_session::VoiceCall;

pub(crate) const SAMPLE_RATE: u32 = 48_000;

pub enum VoiceCmd {
    ApplyMicrophone {
        config: crate::mic_profile::Config,
    },
    RetryNoiseCancellation,
    Connect {
        livekit_url: String,
        alternate_urls: Vec<String>,
        call: VoiceCall,
        report_tx: UnboundedSender<ClientMessage>,
        token: String,
        ice_servers: Vec<IceServer>,
    },
    /// `done` fires once the rooms are closed and the capture is stopped, so a
    /// caller that is about to drop this service can wait for it.
    Disconnect {
        done: Option<tokio::sync::oneshot::Sender<()>>,
    },
    ListDevices,
    SetDevices {
        input: Option<String>,
        output: Option<String>,
    },
    SetMute {
        muted: bool,
    },
    SetDeafen {
        deafened: bool,
    },
    SetBypassSystemProcessing {
        enabled: bool,
    },
    SetVoiceBitrate {
        kbps: u32,
    },
    SetStatsPolling {
        enabled: bool,
    },
    SetSystemAudio {
        enabled: bool,
        target: Option<crate::sysvideo::Target>,
    },
    SetScreenAudio {
        room: Option<(String, String)>,
    },
    SetScreenVideo {
        room: Option<(String, String)>,
        target: crate::sysvideo::Target,
        settings: crate::sysvideo::Settings,
    },
    #[cfg(any(target_os = "android", target_os = "windows"))]
    SetCamera {
        room: Option<(String, String)>,
        device: Option<String>,
        settings: crate::store::Store<crate::settings::ClientSettings>,
        gateway: crate::state::GatewayTx,
    },
    SetStreamVolume {
        pubkey: String,
        gain: f32,
    },
    SyncStreamWatches,
    SetUserVolume {
        pubkey: String,
        gain: f32,
    },
    SetSoundboardVolume {
        percent: u32,
    },
    PlaySound {
        pcm: Arc<[f32]>,
    },
}

#[derive(Clone)]
pub struct VoiceTx(pub UnboundedSender<VoiceCmd>);

impl VoiceTx {
    pub fn send(&self, cmd: VoiceCmd) {
        let _ = self.0.send(cmd);
    }
}

#[cfg(feature = "ui")]
pub fn use_voice_tx() -> VoiceTx {
    dioxus::prelude::use_context::<VoiceTx>()
}

pub fn peak_to_meter_pct(peak_fixed: u32) -> u32 {
    if peak_fixed == 0 {
        return 0;
    }
    let db = 20.0 * (peak_fixed as f64 / 1000.0).log10();
    (((db - METER_FLOOR_DB) / -METER_FLOOR_DB) * 100.0).clamp(0.0, 100.0) as u32
}

pub fn meter_pct_to_peak(pct: u32) -> u32 {
    let db = (pct.min(100) as f64 / 100.0) * -METER_FLOOR_DB + METER_FLOOR_DB;
    let amp = 10f64.powf(db / 20.0);
    ((amp * 1000.0).round() as i64).clamp(1, 1000) as u32
}

pub fn peak_to_db_label(peak_fixed: u32) -> String {
    if peak_fixed == 0 {
        return "−∞".into();
    }
    format!("{:.0} dB", 20.0 * (peak_fixed as f64 / 1000.0).log10())
}

const METER_FLOOR_DB: f64 = -60.0;
