use std::future::Future;
use std::time::Duration;

#[cfg(not(target_family = "wasm"))]
pub use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(not(target_family = "wasm"))]
pub use tokio::time::{Instant, sleep, sleep_until};
#[cfg(target_family = "wasm")]
pub use web_time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elapsed;

impl std::fmt::Display for Elapsed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("deadline has elapsed")
    }
}

impl std::error::Error for Elapsed {}

#[cfg(target_family = "wasm")]
pub async fn sleep(duration: Duration) {
    gloo_timers::future::sleep(duration).await;
}

#[cfg(target_family = "wasm")]
pub async fn sleep_until(deadline: Instant) {
    sleep(deadline.saturating_duration_since(Instant::now())).await;
}

#[cfg(not(target_family = "wasm"))]
pub async fn timeout<F: Future>(duration: Duration, future: F) -> Result<F::Output, Elapsed> {
    tokio::time::timeout(duration, future)
        .await
        .map_err(|_| Elapsed)
}

#[cfg(target_family = "wasm")]
pub async fn timeout<F: Future>(duration: Duration, future: F) -> Result<F::Output, Elapsed> {
    use futures_util::future::{Either, select};
    let future = std::pin::pin!(future);
    let limit = std::pin::pin!(sleep(duration));
    match select(future, limit).await {
        Either::Left((output, _)) => Ok(output),
        Either::Right(_) => Err(Elapsed),
    }
}

/// Ticks at once, then every `period`. A late tick is skipped, never made up
/// in a burst: a background tab's timers are throttled for minutes at a time.
pub struct Interval(Inner);

#[cfg(not(target_family = "wasm"))]
type Inner = tokio::time::Interval;

#[cfg(target_family = "wasm")]
struct Inner {
    period: Duration,
    next: Instant,
}

#[cfg(not(target_family = "wasm"))]
pub fn interval(period: Duration) -> Interval {
    let mut inner = tokio::time::interval(period);
    inner.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    Interval(inner)
}

#[cfg(target_family = "wasm")]
pub fn interval(period: Duration) -> Interval {
    Interval(Inner {
        period,
        next: Instant::now(),
    })
}

impl Interval {
    #[cfg(not(target_family = "wasm"))]
    pub async fn tick(&mut self) {
        self.0.tick().await;
    }

    #[cfg(target_family = "wasm")]
    pub async fn tick(&mut self) {
        sleep_until(self.0.next).await;
        let now = Instant::now();
        self.0.next += self.0.period;
        if self.0.next <= now {
            self.0.next = now + self.0.period;
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_timeout_returns_the_output_or_elapses() {
        assert_eq!(timeout(Duration::from_secs(1), async { 7 }).await, Ok(7));
        let never = std::future::pending::<()>();
        assert_eq!(
            timeout(Duration::from_millis(10), never).await,
            Err(Elapsed)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn an_interval_ticks_at_once_and_skips_what_it_missed() {
        let start = Instant::now();
        let mut ticks = interval(Duration::from_secs(10));
        ticks.tick().await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        tokio::time::advance(Duration::from_secs(35)).await;
        ticks.tick().await;
        ticks.tick().await;
        assert_eq!(start.elapsed(), Duration::from_secs(40));
    }
}
