//! What a browser does differently from a desktop, under one name: the clock,
//! timers, spawned tasks, small files and a WebSocket (#731).

pub mod async_fs;
pub mod clock;
pub mod fs;
pub mod task;
pub mod time;
pub mod ws;

pub use task::{MaybeSend, Task, spawn};
