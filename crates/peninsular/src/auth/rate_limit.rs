//! Rate limiting for authentication endpoints.
//!
//! Provides a trait plus a default in-memory implementation. The in-memory
//! limiter is suitable for single-process deployments and tests; production
//! deployments behind multiple instances should provide a store-backed
//! implementation (Redis, database, etc.).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Errors that can occur while checking a rate limit.
#[derive(Debug, thiserror::Error)]
pub enum RateLimitError {
    /// The limiter lock was poisoned.
    #[error("rate limiter lock poisoned")]
    Poisoned,
}

impl<T> From<PoisonError<T>> for RateLimitError {
    fn from(_: PoisonError<T>) -> Self {
        Self::Poisoned
    }
}

/// A rate limiter that controls how often an action keyed by an identifier may
/// be attempted.
pub trait RateLimiter: Send + Sync + 'static {
    /// Return `true` if the request is allowed, `false` if it exceeds the
    /// configured rate limit.
    fn check(
        &self,
        key: &str,
        max_requests: u32,
        window_seconds: u64,
    ) -> impl std::future::Future<Output = Result<bool, RateLimitError>> + Send;
}

/// Default in-memory rate limiter.
///
/// Tracks a sliding window of request timestamps per key. Expired entries are
/// pruned lazily on each check.
#[derive(Debug, Default)]
pub struct MemoryRateLimiter {
    inner: Mutex<HashMap<String, Vec<Instant>>>,
}

impl MemoryRateLimiter {
    /// Create a new empty limiter.
    pub fn new() -> Self {
        Self::default()
    }
}

impl RateLimiter for MemoryRateLimiter {
    async fn check(
        &self,
        key: &str,
        max_requests: u32,
        window_seconds: u64,
    ) -> Result<bool, RateLimitError> {
        let now = Instant::now();
        let window = Duration::from_secs(window_seconds);

        let mut inner = self.inner.lock()?;
        let attempts = inner.entry(key.to_string()).or_default();

        attempts.retain(|timestamp| now.duration_since(*timestamp) < window);

        if attempts.len() >= max_requests as usize {
            return Ok(false);
        }

        attempts.push(now);
        Ok(true)
    }
}

/// Convenience helper for sign-in attempts.
///
/// Defaults to 5 attempts per 15-minute window.
pub async fn check_login_attempt<L: RateLimiter>(
    limiter: &L,
    identifier: &str,
) -> Result<bool, RateLimitError> {
    limiter.check(identifier, 5, 15 * 60).await
}

/// Convenience helper for password reset requests.
///
/// Defaults to 3 attempts per 1-hour window.
pub async fn check_password_reset<L: RateLimiter>(
    limiter: &L,
    identifier: &str,
) -> Result<bool, RateLimitError> {
    limiter.check(identifier, 3, 60 * 60).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn allows_requests_under_limit() {
        let limiter = MemoryRateLimiter::new();

        assert!(limiter.check("alice", 3, 60).await.unwrap());
        assert!(limiter.check("alice", 3, 60).await.unwrap());
        assert!(limiter.check("alice", 3, 60).await.unwrap());
        assert!(!limiter.check("alice", 3, 60).await.unwrap());
    }

    #[tokio::test]
    async fn keys_are_isolated() {
        let limiter = MemoryRateLimiter::new();

        assert!(limiter.check("alice", 1, 60).await.unwrap());
        assert!(!limiter.check("alice", 1, 60).await.unwrap());
        assert!(limiter.check("bob", 1, 60).await.unwrap());
    }

    #[tokio::test]
    async fn convenience_helpers_apply_their_limits() {
        let limiter = MemoryRateLimiter::new();

        for _ in 0..5 {
            assert!(check_login_attempt(&limiter, "alice").await.unwrap());
        }
        assert!(!check_login_attempt(&limiter, "alice").await.unwrap());

        for _ in 0..3 {
            assert!(check_password_reset(&limiter, "bob").await.unwrap());
        }
        assert!(!check_password_reset(&limiter, "bob").await.unwrap());
    }

    #[tokio::test]
    async fn poisoned_limiter_returns_error() {
        let limiter = MemoryRateLimiter::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = limiter.inner.lock().unwrap();
            panic!("poison the mutex");
        }));
        assert!(result.is_err());

        let err = limiter.check("alice", 1, 60).await.unwrap_err();

        assert!(matches!(err, RateLimitError::Poisoned));
        assert_eq!(err.to_string(), "rate limiter lock poisoned");
    }
}
