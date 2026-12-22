//! The browser half, run under Node by `scripts/test-rt-wasm.sh` against `examples/ws_echo.rs`.
#![cfg(target_family = "wasm")]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gromi_rt::time::{self, Elapsed, Instant};
use gromi_rt::ws::{self, Message};
use wasm_bindgen_test::wasm_bindgen_test;

const ECHO: &str = "ws://127.0.0.1:47631";

#[wasm_bindgen_test]
async fn a_sleep_waits_and_a_timeout_returns_the_output_or_elapses() {
    let start = Instant::now();
    time::sleep(Duration::from_millis(40)).await;
    assert!(start.elapsed() >= Duration::from_millis(35));

    assert_eq!(
        time::timeout(Duration::from_secs(1), async { 7 }).await,
        Ok(7)
    );
    let never = std::future::pending::<()>();
    assert_eq!(
        time::timeout(Duration::from_millis(10), never).await,
        Err(Elapsed)
    );
    assert!(time::SystemTime::now() > time::UNIX_EPOCH);
}

#[wasm_bindgen_test]
async fn an_interval_ticks_at_once_and_skips_what_it_missed() {
    let start = Instant::now();
    let mut ticks = time::interval(Duration::from_millis(40));
    ticks.tick().await;
    assert!(start.elapsed() < Duration::from_millis(30));
    time::sleep(Duration::from_millis(140)).await;
    ticks.tick().await;
    let late = start.elapsed();
    ticks.tick().await;
    assert!(start.elapsed() - late >= Duration::from_millis(30));
}

#[wasm_bindgen_test]
async fn a_dropped_task_keeps_running_and_an_aborted_one_stops() {
    let ran = Rc::new(Cell::new(false));
    let flag = ran.clone();
    drop(gromi_rt::spawn(async move {
        time::sleep(Duration::from_millis(10)).await;
        flag.set(true);
    }));

    let stopped = Rc::new(Cell::new(false));
    let flag = stopped.clone();
    let task = gromi_rt::spawn(async move {
        time::sleep(Duration::from_millis(10)).await;
        flag.set(true);
    });
    task.abort();

    time::sleep(Duration::from_millis(60)).await;
    assert!(ran.get());
    assert!(!stopped.get());
}

#[wasm_bindgen_test]
async fn a_socket_carries_text_and_bytes_and_reports_the_close() {
    let mut socket = ws::connect(ECHO).await.expect("the echo server is running");
    socket.send(Message::Text("hola ñ".into())).await.unwrap();
    assert_eq!(
        socket.next().await,
        Some(Ok(Message::Text("hola ñ".into())))
    );
    socket
        .send(Message::Binary(vec![0, 159, 255]))
        .await
        .unwrap();
    assert_eq!(
        socket.next().await,
        Some(Ok(Message::Binary(vec![0, 159, 255])))
    );
    socket.send(Message::Ping(vec![1])).await.unwrap();
    socket.send(Message::Text("close".into())).await.unwrap();
    assert!(matches!(
        socket.next().await,
        Some(Ok(Message::Close(Some(_))))
    ));
    assert_eq!(socket.next().await, None);
}

#[wasm_bindgen_test]
async fn a_refused_connection_is_an_error() {
    let attempt = time::timeout(Duration::from_secs(5), ws::connect("ws://127.0.0.1:9")).await;
    assert!(matches!(attempt, Ok(Err(_))));
}
