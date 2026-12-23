//! Timers under tokio's names. Natively these *are* tokio's, so moving a call
//! here changes nothing; a page has no timer driver and gets its own.

#[cfg(not(target_family = "wasm"))]
pub use tokio::time::*;
#[cfg(target_family = "wasm")]
pub use web::*;

/// A timer deadline from a clock reading. Natively the two are different types.
#[cfg(not(target_family = "wasm"))]
pub fn from_clock(instant: crate::clock::Instant) -> Instant {
    Instant::from_std(instant)
}

#[cfg(target_family = "wasm")]
pub fn from_clock(instant: crate::clock::Instant) -> Instant {
    instant
}

#[cfg(target_family = "wasm")]
mod web {
    use std::future::Future;
    pub use std::time::Duration;

    pub use crate::clock::Instant;

    pub mod error {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct Elapsed(pub(crate) ());

        impl std::fmt::Display for Elapsed {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("deadline has elapsed")
            }
        }

        impl std::error::Error for Elapsed {}
    }

    pub async fn sleep(duration: Duration) {
        gloo_timers::future::sleep(duration).await;
    }

    pub async fn sleep_until(deadline: Instant) {
        sleep(deadline.saturating_duration_since(Instant::now())).await;
    }

    pub async fn timeout<F: Future>(
        duration: Duration,
        future: F,
    ) -> Result<F::Output, error::Elapsed> {
        use futures_util::future::{Either, select};
        let future = std::pin::pin!(future);
        let limit = std::pin::pin!(sleep(duration));
        match select(future, limit).await {
            Either::Left((output, _)) => Ok(output),
            Either::Right(_) => Err(error::Elapsed(())),
        }
    }

    pub async fn timeout_at<F: Future>(
        deadline: Instant,
        future: F,
    ) -> Result<F::Output, error::Elapsed> {
        timeout(deadline.saturating_duration_since(Instant::now()), future).await
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum MissedTickBehavior {
        #[default]
        Burst,
        Delay,
        Skip,
    }

    /// Ticks at once, then every `period`, as tokio's does.
    pub struct Interval {
        period: Duration,
        next: Instant,
        missed: MissedTickBehavior,
    }

    pub fn interval(period: Duration) -> Interval {
        assert!(!period.is_zero(), "`period` must be non-zero.");
        Interval {
            period,
            next: Instant::now(),
            missed: MissedTickBehavior::default(),
        }
    }

    impl Interval {
        pub fn set_missed_tick_behavior(&mut self, behavior: MissedTickBehavior) {
            self.missed = behavior;
        }

        pub fn period(&self) -> Duration {
            self.period
        }

        pub fn reset_immediately(&mut self) {
            self.next = Instant::now();
        }

        pub async fn tick(&mut self) -> Instant {
            sleep_until(self.next).await;
            let due = self.next;
            let now = Instant::now();
            self.next = match self.missed {
                MissedTickBehavior::Burst => due + self.period,
                MissedTickBehavior::Delay => now + self.period,
                MissedTickBehavior::Skip => {
                    let late = now.saturating_duration_since(due).as_nanos();
                    let period = self.period.as_nanos();
                    let into = Duration::from_nanos((late % period) as u64);
                    now + self.period - into
                }
            };
            due
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_clock_reading_becomes_a_timer_deadline() {
        let deadline = from_clock(crate::clock::Instant::now() + Duration::from_secs(30));
        let started = Instant::now();
        sleep_until(deadline).await;
        assert!(started.elapsed() >= Duration::from_secs(29));
    }
}
