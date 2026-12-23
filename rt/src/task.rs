use std::future::Future;

/// A spawned task. Dropping it leaves the task running; `abort` stops it.
pub struct Task(Handle);

#[cfg(not(target_family = "wasm"))]
type Handle = tokio::task::JoinHandle<()>;
#[cfg(target_family = "wasm")]
type Handle = futures_util::future::AbortHandle;

impl Task {
    pub fn abort(&self) {
        self.0.abort();
    }
}

/// `Send` where there are threads. A page has one, and its sockets are not `Send`.
#[cfg(not(target_family = "wasm"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_family = "wasm")]
pub trait MaybeSend {}
#[cfg(target_family = "wasm")]
impl<T> MaybeSend for T {}

#[cfg(not(target_family = "wasm"))]
pub fn spawn(future: impl Future<Output = ()> + Send + 'static) -> Task {
    Task(tokio::spawn(future))
}

/// No `Send` here: a page has one thread, and its sockets and timers are not `Send`.
#[cfg(target_family = "wasm")]
pub fn spawn(future: impl Future<Output = ()> + 'static) -> Task {
    let (future, handle) = futures_util::future::abortable(future);
    wasm_bindgen_futures::spawn_local(async move {
        let _ = future.await;
    });
    Task(handle)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn a_dropped_task_keeps_running_and_an_aborted_one_stops() {
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        drop(super::spawn(async move {
            crate::time::sleep(Duration::from_millis(10)).await;
            flag.store(true, Ordering::SeqCst);
        }));

        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let task = super::spawn(async move {
            crate::time::sleep(Duration::from_millis(10)).await;
            flag.store(true, Ordering::SeqCst);
        });
        task.abort();

        crate::time::sleep(Duration::from_millis(60)).await;
        assert!(ran.load(Ordering::SeqCst));
        assert!(!stopped.load(Ordering::SeqCst));
    }
}
