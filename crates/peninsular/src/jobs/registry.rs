//! Registry mapping job names to their deserialization + execution handlers.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::jobs::{Job, JobError, Perform};

/// A boxed future returned by a registered job handler.
pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), JobError>> + Send>>;

/// A registry of job handlers.
///
/// The worker pool uses this to dispatch a claimed job to the right
/// `perform` implementation.
#[derive(Default)]
pub struct JobRegistry {
    handlers: HashMap<&'static str, Box<dyn Fn(serde_json::Value) -> JobFuture + Send + Sync>>,
}

impl JobRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a job type so the worker pool can execute it.
    pub fn register<J>(&mut self)
    where
        J: Job + Perform + DeserializeOwned + Serialize + 'static,
    {
        self.handlers.insert(
            J::NAME,
            Box::new(|value| {
                Box::pin(async move {
                    let job: J = serde_json::from_value(value)?;
                    job.perform().await
                })
            }),
        );
    }

    /// Return a handler for the given job name, if one is registered.
    pub fn dispatch(&self, name: &str, payload: serde_json::Value) -> Option<JobFuture> {
        self.handlers.get(name).map(|handler| handler(payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    struct SampleJob {
        value: i32,
    }

    impl Job for SampleJob {
        const NAME: &'static str = "SampleJob";
    }

    impl Perform for SampleJob {
        async fn perform(self) -> Result<(), JobError> {
            if self.value < 0 {
                return Err(JobError::failed("SampleJob", "negative value"));
            }
            Ok(())
        }
    }

    #[test]
    fn registered_job_dispatches() {
        let mut registry = JobRegistry::new();
        registry.register::<SampleJob>();

        let payload = serde_json::json!({ "value": 42 });
        let future = registry.dispatch("SampleJob", payload);

        assert!(future.is_some());
    }

    #[test]
    fn unknown_job_returns_none() {
        let registry = JobRegistry::new();

        assert!(
            registry
                .dispatch("MissingJob", serde_json::json!({}))
                .is_none()
        );
    }

    #[tokio::test]
    async fn dispatch_runs_job_and_reports_payload_errors() {
        let mut registry = JobRegistry::new();
        registry.register::<SampleJob>();

        let ok = registry
            .dispatch("SampleJob", serde_json::json!({ "value": 42 }))
            .unwrap();
        ok.await.unwrap();

        let invalid = registry
            .dispatch("SampleJob", serde_json::json!({ "value": "bad" }))
            .unwrap();
        assert!(matches!(invalid.await, Err(JobError::Serialization(_))));

        let failed = registry
            .dispatch("SampleJob", serde_json::json!({ "value": -1 }))
            .unwrap();
        assert!(matches!(failed.await, Err(JobError::Failed { .. })));
    }
}
