//! Token-bucket speed limiter, shareable between connections and downloads.
//!
//! A download can be given several limiters (its own and the global one);
//! each received chunk waits on all of them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

#[derive(Debug)]
pub struct RateLimiter {
    /// Bytes per second; 0 = unlimited. Can change while downloading.
    rate: AtomicU64,
    bucket: Mutex<Bucket>,
}

#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last: Instant,
}

/// Longest single wait, so a lowered limit can be raised again quickly.
const MAX_WAIT: Duration = Duration::from_secs(2);

impl RateLimiter {
    pub fn new(bytes_per_sec: u64) -> Arc<Self> {
        Arc::new(Self {
            rate: AtomicU64::new(bytes_per_sec),
            bucket: Mutex::new(Bucket {
                tokens: bytes_per_sec as f64,
                last: Instant::now(),
            }),
        })
    }

    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Relaxed)
    }

    pub fn set_rate(&self, bytes_per_sec: u64) {
        self.rate.store(bytes_per_sec, Ordering::Relaxed);
    }

    /// Wait until `n` more bytes fit under the limit.
    pub async fn acquire(&self, n: usize) {
        let rate = self.rate();
        if rate == 0 {
            return;
        }
        let wait = {
            let mut b = self.bucket.lock().await;
            let now = Instant::now();
            let refill = now.duration_since(b.last).as_secs_f64() * rate as f64;
            // Allow at most one second of burst.
            b.tokens = (b.tokens + refill).min(rate as f64);
            b.last = now;
            b.tokens -= n as f64;
            if b.tokens >= 0.0 {
                return;
            }
            Duration::from_secs_f64(-b.tokens / rate as f64)
        };
        tokio::time::sleep(wait.min(MAX_WAIT)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unlimited_never_waits() {
        let l = RateLimiter::new(0);
        let t = Instant::now();
        for _ in 0..1000 {
            l.acquire(1 << 20).await;
        }
        assert!(t.elapsed() < Duration::from_millis(50));
    }

    #[tokio::test]
    async fn limits_throughput() {
        // 100 KB/s: one second of burst, then 100 KB more takes about 1 s.
        let l = RateLimiter::new(100_000);
        let t = Instant::now();
        for _ in 0..20 {
            l.acquire(10_000).await;
        }
        let e = t.elapsed();
        assert!(
            e >= Duration::from_millis(850) && e < Duration::from_millis(1500),
            "{e:?}"
        );
    }
}
