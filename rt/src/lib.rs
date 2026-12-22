//! What a browser does differently from a desktop, under one name: the clock,
//! timers, spawned tasks and a WebSocket (#731).

mod task;
pub mod time;
pub mod ws;

pub use task::{Task, spawn};
