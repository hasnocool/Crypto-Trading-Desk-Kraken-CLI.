use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until};

/// Kraken says public REST requests at one per second or less should stay
/// within normal limits. Use a small safety margin.
pub const fn recommended_public_request_interval() -> Duration {
    Duration::from_millis(1_100)
}

#[derive(Debug)]
pub(crate) struct PublicRateLimiter {
    interval: Duration,
    next_slot: Mutex<Instant>,
}

impl PublicRateLimiter {
    pub(crate) fn new(interval: Duration) -> Self {
        Self { interval, next_slot: Mutex::new(Instant::now()) }
    }

    pub(crate) async fn acquire(&self) {
        let now = Instant::now();
        let mut next_slot = self.next_slot.lock().await;
        let slot = (*next_slot).max(now);
        *next_slot = slot + self.interval;
        drop(next_slot);
        sleep_until(slot).await;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{PublicRateLimiter, recommended_public_request_interval};
    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn default_public_rest_interval_is_at_least_one_second() {
        assert!(recommended_public_request_interval() >= Duration::from_secs(1));
    }

    #[tokio::test]
    async fn concurrent_callers_receive_spaced_slots() {
        let limiter = PublicRateLimiter::new(Duration::from_millis(10));
        let started = Instant::now();
        let first = limiter.acquire();
        let second = limiter.acquire();
        let third = limiter.acquire();
        tokio::join!(first, second, third);
        assert!(started.elapsed() >= Duration::from_millis(20));
    }
}
