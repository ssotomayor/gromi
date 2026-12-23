//! Decoding is symphonia and libwebrtc's Opus natively. A page will use its own
//! decoder when calls arrive (#731); until then no stored sound becomes samples.

use std::sync::Arc;

pub fn decoded(_address: &str, _data_url: &str) -> Result<Arc<[f32]>, String> {
    Err("a browser cannot play stored sounds yet".into())
}
