//! Background job queue built on a dedicated SQLite table.
//!
//! Jobs are structs that implement [`Job`] (metadata and serialization) and
//! [`Perform`] (execution logic). A [`WorkerPool`] polls `peninsular_jobs` and
//! dispatches registered jobs in a dedicated worker process.

pub use config::QueueConfig;
pub use error::JobError;
pub use registry::JobRegistry;
pub use worker::WorkerPool;

mod config;
mod error;
mod record;
mod registry;
mod worker;

/// Metadata and serialization for a background job.
///
/// Implement this trait on a serializable struct, then implement [`Perform`]
/// to define what the job does. Use [`JobRegistry::register`] to make the job
/// executable by a worker pool.
///
/// ```ignore
/// #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
/// struct SendEmail { to: String }
///
/// impl Job for SendEmail {
///     const NAME: &'static str = "SendEmail";
///     const QUEUE: &'static str = "default";
///     const MAX_ATTEMPTS: u32 = 5;
/// }
/// ```
pub trait Job: Send + Sync + Sized + serde::Serialize + serde::de::DeserializeOwned {
    /// Unique job type name used for dispatch.
    const NAME: &'static str;

    /// Queue this job belongs to.
    const QUEUE: &'static str = "default";

    /// Maximum number of execution attempts before marking the job failed.
    const MAX_ATTEMPTS: u32 = 5;

    /// Serialize the job into a JSON value for storage.
    ///
    /// The default implementation uses `serde_json`. Override only if you need
    /// a different serialization format.
    fn into_payload(self) -> Result<serde_json::Value, JobError> {
        serde_json::to_value(&self).map_err(JobError::Serialization)
    }
}

/// Execution logic for a background job.
pub trait Perform: Job {
    /// Execute the job.
    fn perform(self) -> impl std::future::Future<Output = Result<(), JobError>> + Send;
}

/// Enqueue a job to be processed by a worker.
///
/// This is the low-level helper used by [`crate::app::ControllerContext::enqueue`].
/// Most application code should call `ctx.enqueue(job).await` instead.
pub async fn enqueue<J: Job>(db: &crate::db::Database, job: J) -> Result<i64, JobError> {
    enqueue_on(db, J::QUEUE, job).await
}

/// Enqueue a job onto a specific queue.
pub async fn enqueue_on<J: Job>(
    db: &crate::db::Database,
    queue_name: &str,
    job: J,
) -> Result<i64, JobError> {
    let crate::db::Database::Sqlite(pool) = db else {
        return Err(JobError::UnsupportedDialect);
    };

    record::ensure_schema(pool).await?;

    let payload = job.into_payload()?;
    let priority = 0;
    let max_attempts = J::MAX_ATTEMPTS as i32;

    record::insert(pool, queue_name, J::NAME, &payload, priority, max_attempts).await
}

/// Process every claimable job in `queues` once and return how many ran.
///
/// This is intended for tests and one-off administrative drains; it does not
/// poll continuously and returns as soon as no more jobs are available.
pub async fn drain_once(
    db: &crate::db::Database,
    registry: &JobRegistry,
    queues: &[String],
) -> Result<usize, JobError> {
    let crate::db::Database::Sqlite(pool) = db else {
        return Err(JobError::UnsupportedDialect);
    };

    record::ensure_schema(pool).await?;

    let worker_id = format!("drain-{}", std::process::id());
    let mut processed = 0;

    let retry_delays = QueueConfig::default().retry_delays;

    while let Some(record) = record::claim_one(pool, queues, &worker_id).await? {
        WorkerPool::run_record(db, registry, record, &retry_delays).await?;
        processed += 1;
    }

    Ok(processed)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use peninsular_macros::Job;

    use super::*;

    static COUNTER: Mutex<i32> = Mutex::new(0);

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Job)]
    #[job(queue = "default", max_attempts = 3)]
    struct BumpCounter {
        amount: i32,
    }

    impl Perform for BumpCounter {
        async fn perform(self) -> Result<(), JobError> {
            let mut counter = COUNTER.lock().unwrap();
            *counter += self.amount;
            Ok(())
        }
    }

    #[tokio::test]
    async fn enqueue_and_drain_job() {
        *COUNTER.lock().unwrap() = 0;

        let db = crate::testing::test_database().await.unwrap();
        let mut registry = JobRegistry::new();
        registry.register::<BumpCounter>();

        enqueue(&db, BumpCounter { amount: 5 }).await.unwrap();

        let processed = drain_once(&db, &registry, &[String::from("default")])
            .await
            .unwrap();

        assert_eq!(processed, 1);
        assert_eq!(*COUNTER.lock().unwrap(), 5);
    }

    #[tokio::test]
    async fn job_helpers_reject_postgres_database() {
        let db = crate::db::Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let registry = JobRegistry::new();

        assert!(matches!(
            enqueue(&db, BumpCounter { amount: 1 }).await,
            Err(JobError::UnsupportedDialect)
        ));
        assert!(matches!(
            enqueue_on(&db, "mail", BumpCounter { amount: 1 }).await,
            Err(JobError::UnsupportedDialect)
        ));
        assert!(matches!(
            drain_once(&db, &registry, &[]).await,
            Err(JobError::UnsupportedDialect)
        ));
    }
}
