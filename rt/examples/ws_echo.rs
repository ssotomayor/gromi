//! The peer for `tests/web.rs`: echoes text and binary frames, and closes when told "close".

#[cfg(not(target_family = "wasm"))]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use futures_util::{SinkExt, StreamExt};

    let address = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:47631".into());
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .expect("bind the echo address");
    println!("echoing on {address}");
    loop {
        let (stream, _) = listener.accept().await.expect("accept");
        tokio::spawn(async move {
            let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
                return;
            };
            while let Some(Ok(message)) = socket.next().await {
                if message.to_text().is_ok_and(|text| text == "close") {
                    let _ = socket.close(None).await;
                    return;
                }
                let echoed = message.is_text() || message.is_binary();
                if echoed && socket.send(message).await.is_err() {
                    return;
                }
            }
        });
    }
}

#[cfg(target_family = "wasm")]
fn main() {}
