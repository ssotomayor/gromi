//! App sounds are cpal's natively; a page plays none until it has its own (#731).

use std::sync::Arc;

pub fn play(_name: &str) {}

pub fn play_clip(_pcm: Arc<[f32]>, _rate: u32, _gain: f32) {}
