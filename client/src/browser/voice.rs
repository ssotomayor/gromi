//! A page has no native voice engine: calls arrive with the JS room (#731).

pub(crate) use crate::voice_cmd::SAMPLE_RATE;
pub use crate::voice_cmd::{VoiceCmd, VoiceTx};
