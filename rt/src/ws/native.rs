use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::{Sink, SinkExt, Stream, StreamExt};
use tokio_tungstenite::tungstenite;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;

use super::{CloseFrame, Error, Message};

type Tcp = tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>;

/// Over TCP from `connect`, or over any byte stream the caller already holds (`client`).
pub struct Socket<S = Tcp>(WebSocketStream<S>, Option<String>);

impl<S> Socket<S> {
    /// The handshake answer's `Date`; `None` when the server sent none.
    pub fn date(&self) -> Option<&str> {
        self.1.as_deref()
    }
}

pub async fn connect(url: &str) -> Result<Socket, Error> {
    let (stream, answer) = tokio_tungstenite::connect_async(url).await?;
    let date = answer.headers().get("date");
    let date = date.and_then(|date| date.to_str().ok()).map(str::to_owned);
    Ok(Socket(stream, date))
}

/// The client handshake for `url` over `io`: a QUIC stream, or one end of a test's duplex.
pub async fn client<S>(url: &str, io: S) -> Result<Socket<S>, Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (stream, _) = tokio_tungstenite::client_async(url, io).await?;
    Ok(Socket(stream, None))
}

impl<S> From<WebSocketStream<S>> for Socket<S> {
    fn from(stream: WebSocketStream<S>) -> Self {
        Socket(stream, None)
    }
}

impl From<tungstenite::Error> for Error {
    fn from(error: tungstenite::Error) -> Self {
        Error(error.to_string())
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Stream for Socket<S> {
    type Item = Result<Message, Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            let message = match std::task::ready!(self.0.poll_next_unpin(cx)) {
                Some(Ok(message)) => message,
                Some(Err(error)) => return Poll::Ready(Some(Err(error.into()))),
                None => return Poll::Ready(None),
            };
            return Poll::Ready(Some(Ok(match message {
                tungstenite::Message::Text(text) => Message::Text(text),
                tungstenite::Message::Binary(bytes) => Message::Binary(bytes),
                tungstenite::Message::Ping(bytes) => Message::Ping(bytes),
                tungstenite::Message::Pong(bytes) => Message::Pong(bytes),
                tungstenite::Message::Close(frame) => {
                    Message::Close(frame.map(|frame| CloseFrame {
                        code: frame.code.into(),
                        reason: frame.reason.into_owned(),
                    }))
                }
                tungstenite::Message::Frame(_) => continue,
            })));
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Sink<Message> for Socket<S> {
    type Error = Error;

    fn poll_ready(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.0.poll_ready_unpin(cx).map_err(Error::from)
    }

    fn start_send(mut self: Pin<&mut Self>, message: Message) -> Result<(), Error> {
        let message = match message {
            Message::Text(text) => tungstenite::Message::Text(text),
            Message::Binary(bytes) => tungstenite::Message::Binary(bytes),
            Message::Ping(bytes) => tungstenite::Message::Ping(bytes),
            Message::Pong(bytes) => tungstenite::Message::Pong(bytes),
            Message::Close(frame) => {
                tungstenite::Message::Close(frame.map(|frame| tungstenite::protocol::CloseFrame {
                    code: frame.code.into(),
                    reason: frame.reason.into(),
                }))
            }
        };
        self.0.start_send_unpin(message).map_err(Error::from)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.0.poll_flush_unpin(cx).map_err(Error::from)
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.0.poll_close_unpin(cx).map_err(Error::from)
    }
}
