use std::pin::Pin;
use std::task::{Context, Poll};

use futures_channel::mpsc;
use futures_util::{Sink, Stream, StreamExt};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{BinaryType, CloseEvent, Event, MessageEvent, WebSocket};

use super::{CloseFrame, Error, Message};

enum Incoming {
    Open,
    Message(Message),
    Error,
    Closed(CloseFrame),
}

pub struct Socket {
    socket: WebSocket,
    incoming: mpsc::UnboundedReceiver<Incoming>,
    ended: bool,
    // The page calls these for as long as the socket lives; dropping one first would throw there.
    _on_open: Closure<dyn FnMut(Event)>,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(Event)>,
    _on_close: Closure<dyn FnMut(CloseEvent)>,
}

impl Socket {
    /// A page never sees the handshake's headers.
    pub fn date(&self) -> Option<&str> {
        None
    }
}

fn thrown(value: wasm_bindgen::JsValue) -> Error {
    let text = value
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| value.as_string())
        .unwrap_or_else(|| "the browser refused the WebSocket call".into());
    Error(text)
}

/// Resolves once the socket is open, as the native `connect` does, so a caller's
/// "connected" means the same thing on both.
pub async fn connect(url: &str) -> Result<Socket, Error> {
    let socket = WebSocket::new(url).map_err(thrown)?;
    socket.set_binary_type(BinaryType::Arraybuffer);
    let (sender, incoming) = mpsc::unbounded();

    let tx = sender.clone();
    let on_open = Closure::<dyn FnMut(Event)>::new(move |_| {
        let _ = tx.unbounded_send(Incoming::Open);
    });
    let tx = sender.clone();
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let data = event.data();
        let message = match data.as_string() {
            Some(text) => Message::Text(text),
            None => Message::Binary(js_sys::Uint8Array::new(&data).to_vec()),
        };
        let _ = tx.unbounded_send(Incoming::Message(message));
    });
    let tx = sender.clone();
    let on_error = Closure::<dyn FnMut(Event)>::new(move |_| {
        let _ = tx.unbounded_send(Incoming::Error);
    });
    let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
        let _ = sender.unbounded_send(Incoming::Closed(CloseFrame {
            code: event.code(),
            reason: event.reason(),
        }));
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    socket.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));

    let mut socket = Socket {
        socket,
        incoming,
        ended: false,
        _on_open: on_open,
        _on_message: on_message,
        _on_error: on_error,
        _on_close: on_close,
    };
    match socket.incoming.next().await {
        Some(Incoming::Open) => Ok(socket),
        // A page is told only that it failed, never why.
        Some(Incoming::Closed(frame)) if !frame.reason.is_empty() => Err(Error(frame.reason)),
        _ => Err(Error("could not open the connection".into())),
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

impl Stream for Socket {
    type Item = Result<Message, Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.ended {
            return Poll::Ready(None);
        }
        loop {
            return Poll::Ready(match std::task::ready!(self.incoming.poll_next_unpin(cx)) {
                Some(Incoming::Message(message)) => Some(Ok(message)),
                Some(Incoming::Open) => continue,
                Some(Incoming::Error) => Some(Err(Error("the connection failed".into()))),
                Some(Incoming::Closed(frame)) => {
                    self.ended = true;
                    Some(Ok(Message::Close(Some(frame))))
                }
                None => None,
            });
        }
    }
}

impl Sink<Message> for Socket {
    type Error = Error;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, message: Message) -> Result<(), Error> {
        match message {
            Message::Text(text) => self.socket.send_with_str(&text).map_err(thrown),
            Message::Binary(bytes) => self.socket.send_with_u8_array(&bytes).map_err(thrown),
            Message::Ping(_) | Message::Pong(_) => Ok(()),
            Message::Close(None) => self.socket.close().map_err(thrown),
            Message::Close(Some(frame)) => self
                .socket
                .close_with_code_and_reason(frame.code, &frame.reason)
                .map_err(thrown),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(self.socket.close().map_err(thrown))
    }
}
