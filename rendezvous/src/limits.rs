use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use std::sync::{Arc, Mutex};

const MAX_ORIGINS: usize = 8192;
const CONNECTIONS: usize = 1024;
const PER_ORIGIN: usize = 32;
fn origin(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v) => IpAddr::V6((u128::from(v) & (u128::MAX << 64)).into()),
        v => v,
    }
}

#[derive(Default)]
pub(crate) struct Connections {
    counts: Mutex<HashMap<IpAddr, usize>>,
    total: AtomicUsize,
}

pub(crate) struct Slot(Arc<Connections>, IpAddr);
impl Connections {
    pub(crate) fn take(self: &Arc<Self>, ip: IpAddr) -> Option<Arc<Slot>> {
        let ip = origin(ip);
        let mut counts = self.counts.lock().unwrap();
        if self.total.load(Ordering::Relaxed) >= CONNECTIONS {
            return None;
        }
        let count = counts.entry(ip).or_default();
        if *count >= PER_ORIGIN {
            return None;
        }
        *count += 1;
        self.total.fetch_add(1, Ordering::Relaxed);
        Some(Arc::new(Slot(self.clone(), ip)))
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        let mut counts = self.0.counts.lock().unwrap();
        let count = counts.get_mut(&self.1).unwrap();
        *count -= 1;
        if *count == 0 {
            counts.remove(&self.1);
        }
        self.0.total.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A router served without connect info (the server's tests) has no peer
/// address; everyone then shares this one bucket rather than being refused.
const UNKNOWN_PEER: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

const SWEEP_EVERY: usize = 256;

pub struct Limiter {
    burst: usize,
    window: Duration,
    hits: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
    calls: AtomicUsize,
}

impl Limiter {
    pub fn new(burst: usize, window: Duration) -> Self {
        Self {
            burst,
            window,
            hits: Mutex::default(),
            calls: AtomicUsize::new(0),
        }
    }

    pub fn per_minute(burst: usize) -> Self {
        Self::new(burst, Duration::from_secs(60))
    }

    pub fn admit(&self, peer: Option<IpAddr>) -> bool {
        self.admit_at(peer, Instant::now())
    }

    /// Refusals are not recorded, so a flood cannot extend its own lockout:
    /// the budget returns one window after the hits that spent it.
    pub fn admit_at(&self, peer: Option<IpAddr>, now: Instant) -> bool {
        if self.calls.fetch_add(1, Ordering::Relaxed) % SWEEP_EVERY == SWEEP_EVERY - 1 {
            self.sweep(now);
        }
        let peer = origin(peer.unwrap_or(UNKNOWN_PEER));
        let mut map = self.hits.lock().unwrap();
        if map.len() >= MAX_ORIGINS && !map.contains_key(&peer) {
            return false;
        }
        let hits = map.entry(peer).or_default();
        while hits
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.window)
        {
            hits.pop_front();
        }
        if hits.len() >= self.burst {
            return false;
        }
        hits.push_back(now);
        true
    }

    fn sweep(&self, now: Instant) {
        self.hits.lock().unwrap().retain(|_, hits| {
            hits.back()
                .is_some_and(|t| now.duration_since(*t) < self.window)
        });
    }

    pub fn tracked_peers(&self) -> usize {
        self.hits.lock().unwrap().len()
    }
}

pub struct Limits {
    pub resolve: Limiter,
    pub discover: Limiter,
    pub config: Limiter,
    pub control: Limiter,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            resolve: Limiter::per_minute(30),
            discover: Limiter::per_minute(30),
            config: Limiter::per_minute(30),
            control: Limiter::per_minute(10),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(last: u8) -> Option<IpAddr> {
        Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)))
    }

    #[test]
    fn admits_the_burst_refuses_the_next_and_recovers_after_the_window() {
        let limiter = Limiter::new(3, Duration::from_secs(60));
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(limiter.admit_at(ip(1), t0));
        }
        assert!(!limiter.admit_at(ip(1), t0));
        assert!(
            !limiter.admit_at(ip(1), t0 + Duration::from_secs(59)),
            "still inside the window"
        );
        assert!(limiter.admit_at(ip(1), t0 + Duration::from_secs(60)));
    }

    #[test]
    fn peers_do_not_share_a_budget() {
        let limiter = Limiter::new(1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(limiter.admit_at(ip(1), t0));
        assert!(!limiter.admit_at(ip(1), t0));
        assert!(limiter.admit_at(ip(2), t0));
    }

    #[test]
    fn unknown_peers_share_one_bucket() {
        let limiter = Limiter::new(1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(limiter.admit_at(None, t0));
        assert!(!limiter.admit_at(None, t0));
    }

    #[test]
    fn refusals_do_not_extend_the_lockout() {
        let limiter = Limiter::new(1, Duration::from_secs(10));
        let t0 = Instant::now();
        assert!(limiter.admit_at(ip(1), t0));
        for s in 1..10 {
            assert!(!limiter.admit_at(ip(1), t0 + Duration::from_secs(s)));
        }
        assert!(limiter.admit_at(ip(1), t0 + Duration::from_secs(10)));
    }

    #[test]
    fn subnets_and_capacity_are_bounded() {
        let a = "2001:db8::1".parse().unwrap();
        let b = "2001:db8::2".parse().unwrap();
        let l = Limiter::per_minute(1);
        assert!(l.admit(Some(a)));
        assert!(!l.admit(Some(b)));
        for i in 0..MAX_ORIGINS {
            l.admit(Some(IpAddr::V4((i as u32).into())));
        }
        assert_eq!(l.tracked_peers(), MAX_ORIGINS);
        let c = Arc::new(Connections::default());
        let mut slots: Vec<_> = (0..32).map(|_| c.take(a).unwrap()).collect();
        assert!(c.take(b).is_none());
        slots.pop();
        slots.push(c.take(b).unwrap());
        for i in 0..992 {
            slots.push(c.take(IpAddr::V4((i as u32).into())).unwrap());
        }
        assert!(c.take(ip(1).unwrap()).is_none());
        drop(slots);
        assert!(c.take(a).is_some());
    }

    #[test]
    fn idle_peers_are_swept() {
        let limiter = Limiter::new(1, Duration::from_secs(1));
        let t0 = Instant::now();
        for last in 0..=255u8 {
            limiter.admit_at(ip(last), t0);
        }
        assert_eq!(limiter.tracked_peers(), 256);
        let later = t0 + Duration::from_secs(5);
        for _ in 0..SWEEP_EVERY {
            limiter.admit_at(ip(7), later);
        }
        assert_eq!(limiter.tracked_peers(), 1, "only the peer still talking");
    }
}
