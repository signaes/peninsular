//! Worker pool that polls `peninsular_jobs` and executes registered jobs.

use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;

use crate::db::Database;
use crate::jobs::record::{self, JobRecord};
use crate::jobs::{JobError, JobRegistry, QueueConfig};

/// A pool of workers that claim and execute jobs from `peninsular_jobs`.
pub struct WorkerPool {
    db: Database,
    registry: Arc<JobRegistry>,
    config: QueueConfig,
    worker_id: String,
}

impl WorkerPool {
    /// Create a new worker pool.
    pub fn new(db: Database, registry: JobRegistry, config: QueueConfig) -> Self {
        let worker_id = format!("{}-{}", std::process::id(), uuid::Uuid::new_v4());

        Self {
            db,
            registry: Arc::new(registry),
            config,
            worker_id,
        }
    }

    /// Run the worker pool until a shutdown signal is received.
    pub async fn run(self) -> Result<(), JobError> {
        let Database::Sqlite(pool) = &self.db else {
            return Err(JobError::UnsupportedDialect);
        };

        record::ensure_schema(pool).await?;

        let mut running = JoinSet::new();
        let mut shutdown = std::pin::pin!(tokio::signal::ctrl_c());

        loop {
            if running.len() < self.config.concurrency {
                match self.claim_one().await {
                    Ok(Some(record)) => {
                        let db = self.db.clone();
                        let registry = Arc::clone(&self.registry);
                        let retry_delays = self.config.retry_delays.clone();

                        running.spawn(async move {
                            if let Err(err) =
                                Self::run_record(&db, &registry, record, &retry_delays).await
                            {
                                tracing::error!(error = %err, "job failed");
                            }
                        });
                        continue;
                    }
                    Ok(None) if running.is_empty() => {
                        tokio::select! {
                            _ = &mut shutdown => break,
                            _ = tokio::time::sleep(self.config.poll_interval) => {}
                        }
                        continue;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        tracing::error!(error = %err, "failed to claim job");
                        tokio::time::sleep(self.config.poll_interval).await;
                        continue;
                    }
                }
            }

            tokio::select! {
                _ = &mut shutdown => break,
                Some(result) = running.join_next() => {
                    if let Err(err) = result {
                        tracing::error!(error = %err, "job task panicked");
                    }
                }
            }
        }

        tracing::info!("worker pool shutting down, waiting for running jobs");
        while let Some(result) = running.join_next().await {
            if let Err(err) = result {
                tracing::error!(error = %err, "job task panicked during shutdown");
            }
        }

        Ok(())
    }

    async fn claim_one(&self) -> Result<Option<JobRecord>, JobError> {
        let Database::Sqlite(pool) = &self.db else {
            return Err(JobError::UnsupportedDialect);
        };

        record::claim_one(pool, &self.config.queues, &self.worker_id).await
    }

    /// Execute a single claimed job record and update its status.
    pub(crate) async fn run_record(
        db: &Database,
        registry: &JobRegistry,
        record: JobRecord,
        retry_delays: &[Duration],
    ) -> Result<(), JobError> {
        let Database::Sqlite(pool) = db else {
            return Err(JobError::UnsupportedDialect);
        };

        let name = record.job_name.clone();
        let payload = record::deserialize_payload(&record)?;

        let result = match registry.dispatch(&name, payload) {
            Some(future) => future.await,
            None => Err(JobError::NotRegistered(name.clone())),
        };

        match result {
            Ok(()) => {
                record::mark_finished(pool, record.id).await?;
            }
            Err(err) => {
                let error = err.to_string();
                let delay = retry_delay(retry_delays, record.attempts as usize);
                let retry_at = (chrono::Utc::now()
                    + chrono::Duration::seconds(delay.as_secs() as i64))
                .to_rfc3339();

                record::mark_failed_or_reschedule(
                    pool,
                    record.id,
                    record.attempts,
                    record.max_attempts,
                    &retry_at,
                    &error,
                )
                .await?;
            }
        }

        Ok(())
    }
}

fn retry_delay(delays: &[Duration], attempt: usize) -> Duration {
    if attempt == 0 || delays.is_empty() {
        return Duration::ZERO;
    }

    let index = (attempt - 1).min(delays.len() - 1);
    delays[index]
}
