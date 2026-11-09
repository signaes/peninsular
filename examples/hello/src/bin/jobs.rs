//! Dedicated worker binary for background jobs.

use hello::jobs;
use peninsular::{Config, Database, WorkerPool};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let config = Config::load().expect("failed to load configuration");
    let db = Database::connect(&config.jobs_database_url)
        .await
        .expect("failed to connect to jobs database");

    WorkerPool::new(db, jobs::registry(), config.jobs)
        .run()
        .await
        .expect("worker pool failed");
}
