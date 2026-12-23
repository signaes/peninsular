//! Errors that can occur while enqueueing or processing background jobs.

/// Errors that can occur while working with background jobs.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// Failed to serialize or deserialize a job payload.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// The requested job type is not registered with the worker pool.
    #[error("job `{0}` is not registered")]
    NotRegistered(String),

    /// A job failed to execute.
    #[error("job `{name}` failed: {message}")]
    Failed {
        /// The name of the job that failed.
        name: String,

        /// A description of the failure.
        message: String,
    },

    /// The job table or schema operation is not supported for the current dialect.
    #[error("jobs are only supported with SQLite in this version")]
    UnsupportedDialect,

    /// A database error occurred while processing a job.
    #[error("database error: {0}")]
    Database(#[from] crate::db::DbError),
}

impl From<sqlx::Error> for JobError {
    fn from(err: sqlx::Error) -> Self {
        Self::Database(err.into())
    }
}

impl JobError {
    /// Create a generic failure error for a named job.
    pub fn failed(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Failed {
            name: name.into(),
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_display_and_convert() {
        let serialization = JobError::from(serde_json::from_str::<i32>("bad").unwrap_err());
        assert!(serialization.to_string().contains("serialization error"));

        let failed = JobError::failed("SendEmail", "smtp down");
        assert_eq!(failed.to_string(), "job `SendEmail` failed: smtp down");

        let database = JobError::from(sqlx::Error::RowNotFound);
        assert!(matches!(database, JobError::Database(_)));

        assert_eq!(
            JobError::UnsupportedDialect.to_string(),
            "jobs are only supported with SQLite in this version"
        );
        assert_eq!(
            JobError::NotRegistered("Missing".into()).to_string(),
            "job `Missing` is not registered"
        );
    }
}
