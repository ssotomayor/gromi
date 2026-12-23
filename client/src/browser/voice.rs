//! A page's call: the room is `assets/web-voice.js`'s, and this drives it (#731).
//! The native engine's capture, mixing and devices are the browser's own here.

pub(crate) use crate::voice_cmd::SAMPLE_RATE;
#[cfg(feature = "ui")]
pub use crate::voice_cmd::use_voice_tx;
pub use crate::voice_cmd::{
    VoiceCmd, VoiceTx, meter_pct_to_peak, peak_to_db_label, peak_to_meter_pct,
};

const VOICE_JS: &str = include_str!("../../assets/web-voice.js");

/// A stream's volume is the screen room's to apply (`dxScreen.setStreamVolume`).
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

/// The join the page was last told to make, until the room answers or a newer one replaces it.
#[cfg(feature = "ui")]
struct Dial {
    generation: u64,
    call: crate::voice_session::VoiceCall,
    report_tx: tokio::sync::mpsc::UnboundedSender<crate::protocol::ClientMessage>,
}

#[cfg(feature = "ui")]
#[derive(serde::Deserialize)]
#[serde(tag = "__dxf")]
enum FromRoom {
    #[serde(rename = "voice-room")]
    Room {
        generation: u64,
        status: String,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        error: Option<String>,
    },
    #[serde(rename = "voice-speaking")]
    Speaking { speaking: bool },
    #[serde(rename = "voice-mic")]
    Mic { error: String },
    #[serde(rename = "voice-devices")]
    Devices {
        inputs: Vec<String>,
        outputs: Vec<String>,
    },
    #[serde(rename = "voice-playback")]
    Playback { blocked: bool },
    #[serde(rename = "voice-problem")]
    Problem { detail: String },
}

#[cfg(feature = "ui")]
fn connect_js(
    state: &crate::state::AppState,
    urls: &[String],
    token: &str,
    generation: u64,
    ice_servers: &[crate::protocol::IceServer],
) -> String {
    let gains: std::collections::HashMap<&String, f32> = state
        .user_volumes
        .keys()
        .chain(state.user_muted.iter())
        .map(|pubkey| (pubkey, state.voice_gain_of(pubkey)))
        .collect();
    let start = serde_json::json!({
        "muted": state.voice.muted(),
        "deafened": state.voice.deafened(),
        "input": state.selected_input_device,
        "output": state.selected_output_device,
        "soundboard": state.soundboard_volume.min(100) as f32 / 100.0,
        "bitrate": state.voice_bitrate_kbps.max(8) * 1000,
        "gains": gains,
    });
    format!(
        "{}window.dxVoice.connect({},{},{},{},{generation},{},{start});",
        crate::app::livekit_bundle_js(),
        serde_json::to_string(urls).unwrap_or_else(|_| "[]".into()),
        serde_json::Value::from(token),
        serde_json::to_value(crate::e2ee::current_key()).unwrap_or_default(),
        crate::e2ee::enabled(),
        serde_json::to_string(ice_servers).unwrap_or_else(|_| "[]".into()),
    )
}

#[cfg(feature = "ui")]
pub fn spawn_voice_service(
    mut state: crate::store::Store<crate::state::AppState>,
) -> tokio::sync::mpsc::UnboundedSender<VoiceCmd> {
    use crate::protocol::ClientMessage;
    use crate::store::prelude::*;
    use crate::voice_session::{CallState, VoiceEvent};
    use dioxus::prelude::document;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dioxus::prelude::provide_context(StreamPlaybackControls);
    crate::service_task::spawn(async move {
        let run = |js: String| {
            let _ = document::eval(&js);
        };
        let mut room = document::eval(&format!(
            "{VOICE_JS}
            window.__dxfVoiceSink = function (m) {{ try {{ dioxus.send(m); }} catch (e) {{}} }};
            if (!window.__dxfVoiceWired) {{
              window.__dxfVoiceWired = true;
              window.addEventListener('message', function (e) {{
                var d = e.data;
                if (d && typeof d.__dxf === 'string' && d.__dxf.indexOf('voice-') === 0) window.__dxfVoiceSink(d);
              }});
              // A browser plays nothing until the page has been touched once.
              window.addEventListener('pointerdown', function () {{ window.dxVoice.resume(); }}, true);
            }}"
        ));
        let mut generation = 0_u64;
        let mut dial: Option<Dial> = None;
        let mut up: Option<crate::protocol::Id> = None;
        loop {
            tokio::select! {
                command = rx.recv() => {
                    let Some(command) = command else { break };
                    match command {
                        VoiceCmd::Connect { livekit_url, alternate_urls, call, report_tx, token, ice_servers } => {
                            // Dropped only now: until its room closed, peers there were still decrypting it.
                            if state.peek().media_key_is_stale() {
                                state.write().drop_media_key();
                            }
                            if !call.is_current(state.peek().voice_call()) {
                                continue;
                            }
                            generation += 1;
                            up = None;
                            let urls: Vec<String> = std::iter::once(livekit_url).chain(alternate_urls).collect();
                            tracing::info!(channel = %call.channel, addresses = urls.len(), "voice: joining from the page");
                            run(connect_js(&state.peek(), &urls, &token, generation, &ice_servers));
                            dial = Some(Dial { generation, call, report_tx });
                        }
                        VoiceCmd::Disconnect { done } => {
                            generation += 1;
                            dial = None;
                            up = None;
                            let mut left = document::eval("window.dxVoice.disconnect().then(function () { dioxus.send(true); }, function () { dioxus.send(false); });");
                            let _ = gromi_rt::time::timeout(std::time::Duration::from_secs(3), left.recv::<bool>()).await;
                            // A newer call is under way once the server has us in one or a token is minting.
                            let newer_call = {
                                let s = state.peek();
                                matches!(s.voice.call(), CallState::Dialing(_)) || s.server_voice_channel().is_some()
                            };
                            if !newer_call {
                                state.write().end_voice_locally();
                            }
                            if let Some(done) = done {
                                let _ = done.send(());
                            }
                        }
                        VoiceCmd::ListDevices => run("window.dxVoice.listDevices();".into()),
                        VoiceCmd::SetDevices { .. } => {
                            // The UI already owns the latest selection; a queued command must not restore an older one.
                            let (input, output) = {
                                let s = state.peek();
                                (s.selected_input_device.clone(), s.selected_output_device.clone())
                            };
                            run(format!(
                                "window.dxVoice.setDevices({},{});",
                                serde_json::to_value(input).unwrap_or_default(),
                                serde_json::to_value(output).unwrap_or_default(),
                            ));
                        }
                        VoiceCmd::SetMute { muted } => run(format!("window.dxVoice.setMuted({muted});")),
                        VoiceCmd::SetDeafen { deafened } => run(format!("window.dxVoice.setDeafened({deafened});")),
                        VoiceCmd::SetUserVolume { pubkey, gain } => run(format!(
                            "window.dxVoice.setUserVolume({},{});",
                            serde_json::Value::from(pubkey),
                            gain.clamp(0.0, 2.0),
                        )),
                        VoiceCmd::SetSoundboardVolume { percent } => run(format!(
                            "window.dxVoice.setSoundboardVolume({});",
                            percent.min(100) as f32 / 100.0,
                        )),
                        VoiceCmd::PlaySound { .. } => {
                            state.write().error_toast = Some(crate::i18n::text("Playing a sound into a call is not available in the browser yet.", &[]));
                        }
                        // Capture, processing and stream rooms are the native engine's; a page has the browser's.
                        _ => {}
                    }
                }
                message = room.recv::<serde_json::Value>() => {
                    let Ok(message) = message else { break };
                    let Ok(message) = serde_json::from_value::<FromRoom>(message) else { continue };
                    match message {
                        FromRoom::Room { generation: answered, status, url, error } => {
                            if answered != generation {
                                continue;
                            }
                            let error = error.unwrap_or_else(|| "The call could not connect.".into());
                            match status.as_str() {
                                "connected" | "failed" => {
                                    let Some(dialed) = dial.take() else { continue };
                                    if dialed.generation != answered {
                                        continue;
                                    }
                                    let channel = dialed.call.channel;
                                    let connected = status == "connected";
                                    if !dialed.call.is_current(state.peek().voice_call()) {
                                        run("window.dxVoice.disconnect();".into());
                                        continue;
                                    }
                                    let _ = dialed.report_tx.send(ClientMessage::VoiceConnectionReport {
                                        channel_id: channel,
                                        route_revision: dialed.call.route,
                                        connected,
                                    });
                                    if !connected {
                                        tracing::warn!(%error, "voice: the page could not join");
                                        state.write().voice_event(VoiceEvent::Failed { channel, error });
                                    } else if !state.peek().voice.would_change(&VoiceEvent::RoomUp(channel)) {
                                        run("window.dxVoice.disconnect();".into());
                                    } else {
                                        let mut s = state.write();
                                        if let Some(url) = url {
                                            s.set_voice_endpoint(url);
                                        }
                                        s.voice_event(VoiceEvent::RoomUp(channel));
                                        up = Some(channel);
                                    }
                                }
                                "reconnecting" => {
                                    if let Some(channel) = up {
                                        state.write().voice_event(VoiceEvent::RoomReconnecting(channel));
                                    }
                                }
                                "reconnected" => {
                                    if let Some(channel) = up {
                                        state.write().voice_event(VoiceEvent::RoomReconnected(channel));
                                    }
                                }
                                "lost" => {
                                    if let Some(channel) = up.take() {
                                        tracing::warn!(%error, "voice: the page's room ended");
                                        state.write().voice_event(VoiceEvent::RoomLost { channel, error });
                                    }
                                }
                                _ => {}
                            }
                        }
                        FromRoom::Speaking { speaking } => {
                            if state.peek().voice.speaking != speaking {
                                state.write().voice.speaking = speaking;
                            }
                        }
                        FromRoom::Mic { error } => {
                            tracing::warn!(%error, "voice: the microphone is not available");
                            let shown = crate::i18n::text("The browser did not give Gromi a microphone: {0}", std::slice::from_ref(&error));
                            if state.write().voice.set_device_error(Some(shown.clone())) {
                                state.write().error_toast = Some(shown);
                            }
                        }
                        FromRoom::Devices { inputs, outputs } => {
                            let mut s = state.write();
                            s.available_input_devices = inputs;
                            s.available_output_devices = outputs;
                        }
                        FromRoom::Playback { blocked } => {
                            if blocked {
                                state.write().error_toast = Some(crate::i18n::text("Click anywhere to hear the call: the browser waits for a click before it plays sound.", &[]));
                            }
                        }
                        FromRoom::Problem { detail } => tracing::warn!(%detail, "voice: the page's room reported a problem"),
                    }
                }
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
