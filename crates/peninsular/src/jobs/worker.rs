//! Worker pool that polls `peninsular_jobs` and executes registered jobs.

use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;

use crate::db::Database;
use crate::jobs::config::retry_delay;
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
        self.run_until(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
    }

    async fn run_until<F>(self, shutdown_signal: F) -> Result<(), JobError>
    where
        F: std::future::Future<Output = ()>,
    {
        let Database::Sqlite(pool) = &self.db else {
            return Err(JobError::UnsupportedDialect);
        };

        record::ensure_schema(pool).await?;

        let mut running = JoinSet::new();
        let mut shutdown = std::pin::pin!(shutdown_signal);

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

#[cfg(test)]
mod tests {
    use peninsular_macros::Job;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::jobs::Perform;
    use crate::jobs::record;

    #[derive(Debug, Clone, Serialize, Deserialize, Job)]
    struct OkJob {}

    impl Perform for OkJob {
        async fn perform(self) -> Result<(), JobError> {
            Ok(())
        }
    }

    #[derive(Debug, Clone, Serialize, Deserialize, Job)]
    #[job(max_attempts = 2)]
    struct FailingJob {
        message: String,
    }

    impl Perform for FailingJob {
        async fn perform(self) -> Result<(), JobError> {
            Err(JobError::failed("FailingJob", self.message))
        }
    }

    async fn claimed(
        pool: &sqlx::SqlitePool,
        name: &str,
        payload: serde_json::Value,
        max_attempts: i32,
    ) -> JobRecord {
        record::insert(pool, "default", name, &payload, 0, max_attempts)
            .await
            .unwrap();
        record::claim_one(pool, &["default".to_string()], "worker")
            .await
            .unwrap()
            .unwrap()
    }

    async fn status(pool: &sqlx::SqlitePool, id: i64) -> (String, Option<String>) {
        sqlx::query_as("SELECT status, last_error FROM peninsular_jobs WHERE id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn run_record_handles_success_missing_handler_and_retries() {
        let db = crate::testing::test_database().await.unwrap();
        let Database::Sqlite(pool) = &db else {
            panic!("expected sqlite");
        };
        record::ensure_schema(pool).await.unwrap();

        let mut registry = JobRegistry::new();
        registry.register::<OkJob>();
        let ok_record = claimed(pool, "OkJob", serde_json::json!({}), 1).await;
        let ok_id = ok_record.id;
        WorkerPool::run_record(&db, &registry, ok_record, &[])
            .await
            .unwrap();
        assert_eq!(status(pool, ok_id).await.0, "finished");

        let missing_record = claimed(pool, "MissingJob", serde_json::json!({}), 1).await;
        let missing_id = missing_record.id;
        WorkerPool::run_record(&db, &registry, missing_record, &[])
            .await
            .unwrap();
        let (missing_status, missing_error) = status(pool, missing_id).await;
        assert_eq!(missing_status, "failed");
        assert!(missing_error.unwrap().contains("not registered"));

        registry.register::<FailingJob>();
        let first = claimed(
            pool,
            "FailingJob",
            serde_json::json!({ "message": "boom" }),
            2,
        )
        .await;
        let failing_id = first.id;
        WorkerPool::run_record(&db, &registry, first, &[])
            .await
            .unwrap();
        let (retry_status, retry_error) = status(pool, failing_id).await;
        assert_eq!(retry_status, "pending");
        assert_eq!(
            retry_error.as_deref(),
            Some("job `FailingJob` failed: boom")
        );

        let second = record::claim_one(pool, &["default".to_string()], "worker")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second.id, failing_id);
        assert_eq!(second.attempts, 2);
        WorkerPool::run_record(&db, &registry, second, &[])
            .await
            .unwrap();
        assert_eq!(status(pool, failing_id).await.0, "failed");
    }

    #[tokio::test]
    async fn worker_pool_runs_jobs_until_shutdown() {
        let db = crate::testing::test_database().await.unwrap();
        let Database::Sqlite(pool) = &db else {
            panic!("expected sqlite");
        };
        let query_pool = pool.clone();
        record::ensure_schema(pool).await.unwrap();
        record::insert(pool, "default", "OkJob", &serde_json::json!({}), 0, 1)
            .await
            .unwrap();

        let mut registry = JobRegistry::new();
        registry.register::<OkJob>();
        let config = QueueConfig {
            queues: vec!["default".to_string()],
            concurrency: 1,
            poll_interval: Duration::from_millis(5),
            retry_delays: vec![],
        };
        let worker = WorkerPool::new(db, registry, config);
        let (shutdown, receiver) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(worker.run_until(async {
            let _ = receiver.await;
        }));

        let mut finished = false;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let (job_status, _) = status(&query_pool, 1).await;
            if job_status == "finished" {
                finished = true;
                break;
            }
        }

        let _ = shutdown.send(());
        handle.await.unwrap().unwrap();
        assert!(finished);
    }

    #[tokio::test]
    async fn worker_pool_rejects_postgres_database() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let worker = WorkerPool::new(db, JobRegistry::new(), QueueConfig::default());

        assert!(matches!(
            worker.run().await,
            Err(JobError::UnsupportedDialect)
        ));
    }

    #[tokio::test]
    async fn run_record_rejects_postgres_database() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let record = JobRecord {
            id: 1,
            queue_name: "default".into(),
            job_name: "OkJob".into(),
            payload: "{}".into(),
            priority: 0,
            status: "running".into(),
            attempts: 1,
            max_attempts: 1,
            scheduled_at: String::new(),
            locked_by: None,
            locked_at: None,
            finished_at: None,
            last_error: None,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let result = WorkerPool::run_record(&db, &JobRegistry::new(), record, &[]).await;

        assert!(matches!(result, Err(JobError::UnsupportedDialect)));
    }
}
