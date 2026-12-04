use std::time::Duration;
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{Instant, sleep_until};

/// Kraken says public REST requests at one per second or less should stay
/// within normal limits. Use a small safety margin.
pub const fn recommended_public_request_interval() -> Duration {
    Duration::from_millis(1_100)
}

/// Permit retains the mutex until the HTTP request has been initiated and
/// response headers are received. This avoids a burst when a task is delayed
/// after merely reserving a time slot.
pub(crate) struct PublicRatePermit<'a> {
    _guard: MutexGuard<'a, Instant>,
}

#[derive(Debug)]
pub(crate) struct PublicRateLimiter {
    interval: Duration,
    next_slot: Mutex<Instant>,
}

impl PublicRateLimiter {
    pub(crate) fn new(interval: Duration) -> Self {
        Self {
            interval,
            next_slot: Mutex::new(Instant::now()),
        }
    }

    pub(crate) async fn acquire(&self) -> PublicRatePermit<'_> {
        let mut next_slot = self.next_slot.lock().await;
        let slot = (*next_slot).max(Instant::now());
        sleep_until(slot).await;
        *next_slot = Instant::now() + self.interval;
        PublicRatePermit { _guard: next_slot }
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
        let limiter = std::sync::Arc::new(PublicRateLimiter::new(Duration::from_millis(10)));
        let started = Instant::now();

        let run_slot = |limiter: std::sync::Arc<PublicRateLimiter>| async move {
            let permit = limiter.acquire().await;
            drop(permit);
        };

        let first = run_slot(limiter.clone());
        let second = run_slot(limiter.clone());
        let third = run_slot(limiter.clone());
        tokio::join!(first, second, third);

        assert!(started.elapsed() >= Duration::from_millis(20));
    }
}
