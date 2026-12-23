//! Dedicated worker binary for background jobs.

use hello::jobs;
use peninsular::{Config, Database, WorkerPool};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let config = Config::load()?;
    let db = Database::connect(&config.jobs_database_url).await?;

    WorkerPool::new(db, jobs::registry(), config.jobs)
        .run()
        .await?;
    Ok(())
}
