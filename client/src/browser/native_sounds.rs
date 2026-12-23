//! App sounds are cpal's natively; a page plays none until it has its own (#731).

use std::sync::Arc;

pub fn play(_name: &str) {}

pub fn play_clip(_pcm: Arc<[f32]>, _rate: u32, _gain: f32) {}

pub fn preview(_name: &str) {}

pub fn call_ring(_name: Option<&str>) {}

pub fn configure(_volume: u8, _output: Option<String>) {}

pub fn configure_policy(_enabled: bool) {}
