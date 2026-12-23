//! Worker-pool configuration for the background job queue.

use std::time::Duration;

/// Configuration for the background job worker pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueConfig {
    /// Queues to poll, in priority order.
    pub queues: Vec<String>,

    /// Maximum number of jobs to run concurrently.
    pub concurrency: usize,

    /// How long to sleep when no jobs are available.
    pub poll_interval: Duration,

    /// Delays before each retry attempt, in seconds.
    pub retry_delays: Vec<Duration>,
}

impl QueueConfig {
    /// Retry delay to use after the `attempt`th failure.
    ///
    /// `attempt` is 1-based. If no delay is configured for the attempt,
    /// the last configured delay is used.
    pub fn retry_delay(&self, attempt: usize) -> Duration {
        retry_delay(&self.retry_delays, attempt)
    }
}

pub(crate) fn retry_delay(delays: &[Duration], attempt: usize) -> Duration {
    if attempt == 0 || delays.is_empty() {
        return Duration::ZERO;
    }

    let index = (attempt - 1).min(delays.len() - 1);
    delays[index]
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            queues: vec!["default".to_string()],
            concurrency: 5,
            poll_interval: Duration::from_secs(5),
            retry_delays: vec![
                Duration::from_secs(0),
                Duration::from_secs(15),
                Duration::from_secs(60),
                Duration::from_secs(300),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_defaults_to_zero_for_first_attempt() {
        let config = QueueConfig::default();

        assert_eq!(config.retry_delay(0), Duration::ZERO);
        assert_eq!(config.retry_delay(1), Duration::ZERO);
    }

    #[test]
    fn retry_delay_uses_last_configured_delay_when_exhausted() {
        let config = QueueConfig {
            retry_delays: vec![Duration::from_secs(1), Duration::from_secs(2)],
            ..Default::default()
        };

        assert_eq!(config.retry_delay(2), Duration::from_secs(2));
        assert_eq!(config.retry_delay(5), Duration::from_secs(2));
    }
}
