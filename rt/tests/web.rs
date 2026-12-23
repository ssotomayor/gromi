//! The browser half, run under Node by `scripts/test-rt-wasm.sh` against `examples/ws_echo.rs`.
#![cfg(target_family = "wasm")]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gromi_rt::clock::{SystemTime, UNIX_EPOCH};
use gromi_rt::time::{self, Instant, MissedTickBehavior};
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
    assert!(
        time::timeout(Duration::from_millis(10), never)
            .await
            .is_err()
    );
    let soon = Instant::now() + Duration::from_millis(10);
    assert!(
        time::timeout_at(soon, std::future::pending::<()>())
            .await
            .is_err()
    );
    assert!(SystemTime::now() > UNIX_EPOCH);
}

#[wasm_bindgen_test]
async fn an_interval_ticks_at_once_then_bursts_or_skips_what_it_missed() {
    let period = Duration::from_millis(40);
    let start = Instant::now();
    let mut burst = time::interval(period);
    let mut skip = time::interval(period);
    skip.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let burst_first = burst.tick().await;
    let skip_first = skip.tick().await;
    assert!(burst_first.duration_since(start) < period);

    time::sleep(Duration::from_millis(140)).await;
    for missed in 1..=3 {
        assert_eq!(burst.tick().await, burst_first + period * missed);
    }
    assert!(burst_first + period * 3 <= Instant::now());

    skip.tick().await;
    let caught_up = Instant::now();
    let next = skip.tick().await;
    assert!(next > caught_up);
    let since_first = next.duration_since(skip_first);
    assert!(since_first >= period * 4, "{since_first:?}");
    assert_eq!(since_first.as_nanos() % period.as_nanos(), 0);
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

#[wasm_bindgen_test]
async fn a_held_file_is_read_by_path_until_it_is_released() {
    use gromi_rt::fs;
    use std::io::{ErrorKind, Read};
    use std::path::Path;

    let path = Path::new("/gromi-picked/1/photo.png");
    assert_eq!(
        fs::File::open(path).err().map(|e| e.kind()),
        Some(ErrorKind::NotFound)
    );
    fs::hold(path, vec![7u8; 1000]);

    let file = fs::File::open(path).unwrap();
    let metadata = file.metadata().unwrap();
    assert!(metadata.is_file() && metadata.len() == 1000);
    let mut some = Vec::new();
    file.take(11).read_to_end(&mut some).unwrap();
    assert_eq!(some, [7u8; 11]);
    assert_eq!(fs::read(path).unwrap().len(), 1000);
    assert_eq!(gromi_rt::async_fs::read(path).await.unwrap().len(), 1000);
    assert!(!fs::exists(path), "held, not stored");

    fs::release(path);
    assert!(fs::File::open(path).is_err() && fs::read(path).is_err());
    assert!(gromi_rt::async_fs::read(path).await.is_err());
}

#[wasm_bindgen_test]
fn a_file_is_a_page_storage_entry_under_its_path() {
    use gromi_rt::fs;
    use std::io::ErrorKind;
    use std::path::Path;

    let dir = Path::new("/gromi-test/config");
    fs::remove_dir_all(dir).unwrap();
    let settings = dir.join("settings.json");
    assert!(!fs::exists(&settings));
    assert_eq!(
        fs::read_to_string(&settings).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        fs::remove_file(&settings).unwrap_err().kind(),
        ErrorKind::NotFound
    );

    fs::create_dir_all(dir).unwrap();
    fs::write(&settings, r#"{"theme":"día"}"#).unwrap();
    fs::write_private(&settings, r#"{"theme":"noche"}"#).unwrap();
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        r#"{"theme":"noche"}"#
    );
    assert!(fs::exists(&settings) && fs::exists(dir));

    let bytes = [0u8, 159, 146, 150, 255];
    let sealed = dir.join("bookmarks").join("owner.sealed");
    fs::write(&sealed, bytes).unwrap();
    assert_eq!(fs::read(&sealed).unwrap(), bytes);
    assert_eq!(
        fs::read_to_string(&sealed).unwrap_err().kind(),
        ErrorKind::InvalidData
    );

    assert_eq!(fs::read_dir(dir).unwrap(), std::slice::from_ref(&settings));
    assert_eq!(
        fs::read_dir(dir.join("bookmarks")).unwrap(),
        std::slice::from_ref(&sealed)
    );
    assert!(fs::read_dir(dir.join("never")).unwrap().is_empty());

    let moved = dir.join("settings.migrated.json");
    fs::rename(&settings, &moved).unwrap();
    assert!(!fs::exists(&settings) && fs::exists(&moved));
    assert_eq!(
        fs::rename(&settings, &moved).unwrap_err().kind(),
        ErrorKind::NotFound
    );

    let blob = vec![b'a'; fs::MAX_FILE_BYTES + 1];
    assert_eq!(
        fs::write(dir.join("blob"), blob).unwrap_err().kind(),
        ErrorKind::FileTooLarge
    );

    let neighbour = Path::new("/gromi-test/config-other/keep");
    fs::write(neighbour, "kept").unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(!fs::exists(dir) && !fs::exists(&moved) && !fs::exists(&sealed));
    assert_eq!(fs::read_to_string(neighbour).unwrap(), "kept");
    fs::remove_file(neighbour).unwrap();
}
