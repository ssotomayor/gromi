//! A client WebSocket: `connect`, then a `Stream` of what arrives and a `Sink` for what goes out.

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
pub use native::{Socket, connect};
#[cfg(target_family = "wasm")]
pub use web::{Socket, connect};

/// Whether a `Ping` reaches the peer. A page cannot send one, and never sees a
/// `Pong`: the browser answers pings itself, so liveness there is its `Close`.
pub const PINGS: bool = cfg!(not(target_family = "wasm"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub(crate) String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
