//! Scaffold templates for `peninsular new`.

/// Return the contents of the generated `Peninsular.toml`.
pub fn peninsular_toml(name: &str) -> String {
    format!(
        r#"[application]
name = "{name}"
env = "development"

[server]
bind = "127.0.0.1:3000"

[database]
url = "sqlite:./db/development.db"
auto_migrate = true

[jobs]
# database_url = "sqlite:./db/development_jobs.db"
queues = ["default"]
concurrency = 4
poll_interval = 5
retry_delays = [0, 30, 300, 1800]

[views]
root = "app/views"
default_layout = "application"

[sessions]
secret_key = "change-me-in-production"
cookie_name = "peninsular_session"
"#
    )
}

/// Return the contents of the generated `.gitignore`.
pub fn gitignore() -> &'static str {
    r#"/target
/db
/test.db
"#
}

/// Return the contents of the generated `src/main.rs`.
pub fn main_rs(name: &str) -> String {
    let crate_name = crate_name(name);
    format!(
        r#"//! Peninsular application entry point.

use peninsular::{{Application, Config}};
use {crate_name}::views;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {{
    tracing_subscriber::fmt::init();

    let config = Config::load()?;
    let view = views::view()?;
    let app = Application::new_with_view(config, view).await?;

    app.run().await?;
    Ok(())
}}
"#
    )
}

/// Return the contents of the generated `src/lib.rs`.
pub fn lib_rs() -> &'static str {
    r#"//! Peninsular application library.
//!
//! Agent skills live in `.agents/skills/`; refresh them with
//! `peninsular skills install`.

pub mod controllers;
pub mod jobs;
pub mod models;
pub mod seeds;
pub mod views;
"#
}

/// Return the contents of the generated `src/controllers.rs`.
pub fn controllers_rs() -> &'static str {
    "//! Application controllers.\n\n"
}

/// Return the contents of the generated `src/models.rs`.
pub fn models_rs() -> &'static str {
    "//! Application models.\n\n"
}

/// Return the contents of the generated `src/views.rs`.
pub fn views_rs() -> &'static str {
    r#"//! Embedded view engine.

peninsular::embed_views!("app/views");
"#
}

/// Return the contents of the generated `src/jobs.rs`.
pub fn jobs_rs() -> &'static str {
    r#"//! Background job registry.

use peninsular::JobRegistry;

/// Build the registry of background jobs for this application.
pub fn registry() -> JobRegistry {
    let mut registry = JobRegistry::new();
    register_all(&mut registry);
    registry
}

fn register_all(_registry: &mut JobRegistry) {}
"#
}

/// Return the contents of the generated `src/bin/jobs.rs`.
pub fn bin_jobs_rs(name: &str) -> String {
    let crate_name = crate_name(name);
    format!(
        r#"//! Dedicated worker binary for background jobs.

use peninsular::{{Config, Database, WorkerPool}};
use {crate_name}::jobs;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {{
    tracing_subscriber::fmt::init();

    let config = Config::load()?;
    let db = Database::connect(&config.jobs_database_url).await?;

    WorkerPool::new(db, jobs::registry(), config.jobs)
        .run()
        .await?;
    Ok(())
}}
"#
    )
}

/// Convert a project name into a valid Rust crate identifier.
pub fn crate_name(name: &str) -> String {
    name.replace('-', "_")
}

/// Return the contents of the generated `src/seeds.rs`.
pub fn seeds_rs() -> &'static str {
    r#"//! Application-owned seed hook.

use std::fmt;

use peninsular::{Database, DbError};

/// Summary returned by [`run`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SeedReport {
    /// Number of records created by the seed hook.
    pub created: usize,
}

impl fmt::Display for SeedReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "created {} records", self.created)
    }
}

/// Error returned when the seed hook fails.
#[derive(Debug)]
pub enum SeedError {
    /// A database operation failed.
    Database(DbError),
}

impl fmt::Display for SeedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "database error: {error}"),
        }
    }
}

impl std::error::Error for SeedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
        }
    }
}

impl From<DbError> for SeedError {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// Populate the development database with typed models.
///
/// The hook is owned by the application: write the records with your models
/// and repositories, not raw SQL files. It must be idempotent — running
/// `peninsular seed` twice must leave the database in the same state, so check
/// for an existing record or use an upsert before inserting.
pub async fn run(_db: &Database) -> Result<SeedReport, SeedError> {
    Ok(SeedReport { created: 0 })
}
"#
}

/// Return the contents of the generated `src/bin/seed.rs`.
pub fn bin_seed_rs(name: &str) -> String {
    let crate_name = crate_name(name);
    format!(
        r#"//! Seed binary for development data.

use peninsular::{{Config, Database}};
use {crate_name}::seeds;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {{
    tracing_subscriber::fmt::init();

    let root = std::env::current_dir()?;
    let config = Config::load_from(&root)?;
    let db = Database::connect(&config.database_url).await?;
    db.run_migrations(&root).await?;

    let report = seeds::run(&db).await?;
    println!("seed: {{report}}");
    Ok(())
}}
"#
    )
}

/// Return the contents of the generated `app/views/insular.json`.
pub fn insular_json() -> &'static str {
    r#"{
  "layout": "application"
}
"#
}

/// Return the contents of the generated default layout.
pub fn layout_html() -> &'static str {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{{ title }}</title>
</head>
<body>
  <main>
    <slot></slot>
  </main>
</body>
</html>
"#
}

/// Return the contents of the generated home page.
pub fn index_html() -> &'static str {
    r#"<h1>{{ title }}</h1>
<p>Welcome to your new Peninsular app.</p>
"#
}
