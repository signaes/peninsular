//! Database record and queries for the `peninsular_jobs` table.

use chrono::Utc;
use serde::de::DeserializeOwned;
use sqlx::SqlitePool;

use crate::jobs::JobError;

/// A row from the `peninsular_jobs` table.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct JobRecord {
    /// Unique job identifier.
    pub id: i64,

    /// Queue this job belongs to.
    pub queue_name: String,

    /// Registered name of the job type.
    pub job_name: String,

    /// JSON-encoded job payload.
    pub payload: String,

    /// Lower values are processed first.
    pub priority: i32,

    /// Current job status.
    pub status: String,

    /// Number of execution attempts so far.
    pub attempts: i32,

    /// Maximum number of attempts before the job is marked failed.
    pub max_attempts: i32,

    /// RFC3339 timestamp after which the job may be processed.
    pub scheduled_at: String,

    /// Worker id that currently holds this job, if any.
    pub locked_by: Option<String>,

    /// RFC3339 timestamp when the job was claimed, if any.
    pub locked_at: Option<String>,

    /// RFC3339 timestamp when the job finished or failed, if any.
    pub finished_at: Option<String>,

    /// Error message from the last failed attempt, if any.
    pub last_error: Option<String>,

    /// RFC3339 timestamp when the row was created.
    pub created_at: String,

    /// RFC3339 timestamp when the row was last updated.
    pub updated_at: String,
}

/// Ensure the job queue table and indexes exist.
pub async fn ensure_schema(pool: &SqlitePool) -> Result<(), JobError> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS peninsular_jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            queue_name TEXT NOT NULL DEFAULT 'default',
            job_name TEXT NOT NULL,
            payload TEXT NOT NULL,
            priority INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'pending',
            attempts INTEGER NOT NULL DEFAULT 0,
            max_attempts INTEGER NOT NULL DEFAULT 5,
            scheduled_at TEXT NOT NULL,
            locked_by TEXT,
            locked_at TEXT,
            finished_at TEXT,
            last_error TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_peninsular_jobs_poll
            ON peninsular_jobs(queue_name, status, scheduled_at, priority, id);

        CREATE INDEX IF NOT EXISTS idx_peninsular_jobs_locked_by
            ON peninsular_jobs(locked_by);
        ",
    )
    .execute(pool)
    .await?;

    Ok(())
}

/// Insert a new pending job and return its id.
pub async fn insert(
    pool: &SqlitePool,
    queue_name: &str,
    job_name: &str,
    payload: &serde_json::Value,
    priority: i32,
    max_attempts: i32,
) -> Result<i64, JobError> {
    let now = Utc::now().to_rfc3339();
    let payload = serde_json::to_string(payload)?;

    let id = sqlx::query_scalar(
        "INSERT INTO peninsular_jobs
         (queue_name, job_name, payload, priority, status, attempts, max_attempts,
          scheduled_at, locked_by, locked_at, finished_at, last_error, created_at, updated_at)
         VALUES (?, ?, ?, ?, 'pending', 0, ?, ?, NULL, NULL, NULL, NULL, ?, ?)
         RETURNING id",
    )
    .bind(queue_name)
    .bind(job_name)
    .bind(&payload)
    .bind(priority)
    .bind(max_attempts)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .fetch_one(pool)
    .await?;

    Ok(id)
}

/// Atomically claim the next available job from one of the given queues.
///
/// The query increments `attempts` and sets `status` to `running` so the same
/// job cannot be claimed by another worker in the same statement.
pub async fn claim_one(
    pool: &SqlitePool,
    queues: &[String],
    worker_id: &str,
) -> Result<Option<JobRecord>, JobError> {
    let now = Utc::now().to_rfc3339();
    let placeholders = queues.iter().map(|_| "?").collect::<Vec<_>>().join(", ");

    let sql = format!(
        "UPDATE peninsular_jobs
         SET status = 'running',
             locked_by = ?,
             locked_at = ?,
             attempts = attempts + 1,
             updated_at = ?
         WHERE id = (
             SELECT id FROM peninsular_jobs
             WHERE queue_name IN ({placeholders})
               AND status = 'pending'
               AND scheduled_at <= ?
             ORDER BY priority ASC, scheduled_at ASC, id ASC
             LIMIT 1
         )
         RETURNING id, queue_name, job_name, payload, priority, status, attempts,
                   max_attempts, scheduled_at, locked_by, locked_at, finished_at,
                   last_error, created_at, updated_at"
    );

    let mut query = sqlx::query_as::<_, JobRecord>(&sql)
        .bind(worker_id)
        .bind(&now)
        .bind(&now);

    for queue in queues {
        query = query.bind(queue);
    }

    query = query.bind(&now);

    let record = query.fetch_optional(pool).await?;
    Ok(record)
}

/// Deserialize a job record's payload into the target job type.
pub fn deserialize_payload<T: DeserializeOwned>(record: &JobRecord) -> Result<T, JobError> {
    serde_json::from_str(&record.payload).map_err(JobError::Serialization)
}

/// Mark a job as finished successfully.
pub async fn mark_finished(pool: &SqlitePool, id: i64) -> Result<(), JobError> {
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE peninsular_jobs
         SET status = 'finished',
             finished_at = ?,
             locked_by = NULL,
             locked_at = NULL,
             updated_at = ?
         WHERE id = ?",
    )
    .bind(&now)
    .bind(&now)
    .bind(id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Mark a job as failed or reschedule it for retry.
pub async fn mark_failed_or_reschedule(
    pool: &SqlitePool,
    id: i64,
    attempts: i32,
    max_attempts: i32,
    retry_at: &str,
    error: &str,
) -> Result<(), JobError> {
    let now = Utc::now().to_rfc3339();

    if attempts < max_attempts {
        sqlx::query(
            "UPDATE peninsular_jobs
             SET status = 'pending',
                 scheduled_at = ?,
                 last_error = ?,
                 locked_by = NULL,
                 locked_at = NULL,
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(retry_at)
        .bind(error)
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    } else {
        sqlx::query(
            "UPDATE peninsular_jobs
             SET status = 'failed',
                 finished_at = ?,
                 last_error = ?,
                 locked_by = NULL,
                 locked_at = NULL,
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(&now)
        .bind(error)
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    }

    Ok(())
}
