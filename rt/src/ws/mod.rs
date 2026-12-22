//! A client WebSocket: `connect`, then a `Stream` of what arrives and a `Sink` for what goes out.

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
pub use native::{Socket, client, connect};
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
    Close(Option<CloseFrame>),
}

impl Message {
    /// The payload's bytes; a close counts its reason.
    pub fn len(&self) -> usize {
        match self {
            Message::Text(text) => text.len(),
            Message::Binary(bytes) | Message::Ping(bytes) | Message::Pong(bytes) => bytes.len(),
            Message::Close(frame) => frame.as_ref().map_or(0, |frame| frame.reason.len()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Message::Text(_))
    }

    pub fn is_ping(&self) -> bool {
        matches!(self, Message::Ping(_))
    }

    pub fn is_pong(&self) -> bool {
        matches!(self, Message::Pong(_))
    }

    pub fn is_close(&self) -> bool {
        matches!(self, Message::Close(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseFrame {
    pub code: u16,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub(crate) String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
