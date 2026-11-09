//! Database migration command.

use anyhow::{Context, Result};
use peninsular::{Config, Database};

/// Run pending migrations for the application in the current directory.
pub async fn run() -> Result<()> {
    let root = std::env::current_dir().context("failed to determine current directory")?;
    let config = Config::load_from(&root).context("failed to load configuration")?;

    run_in(&root, config).await
}

async fn run_in(root: &std::path::Path, config: peninsular::Config) -> Result<()> {
    let db = Database::connect(&config.database_url)
        .await
        .context("failed to connect to database")?;

    db.run_migrations(root)
        .await
        .context("failed to run migrations")?;

    tracing::info!("migrations applied successfully");

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn applies_pending_migration() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("app/views")).unwrap();
        fs::create_dir_all(root.path().join("migrations/sqlite")).unwrap();
        fs::write(
            root.path().join("migrations/sqlite/001_initial.sql"),
            "CREATE TABLE things (id INTEGER PRIMARY KEY);",
        )
        .unwrap();

        let mut config = Config::load_from(root.path()).unwrap();
        config.database_url = format!("sqlite:{}", root.path().join("test.db").display());

        run_in(root.path(), config).await.unwrap();

        let db = Database::connect(&format!("sqlite:{}", root.path().join("test.db").display()))
            .await
            .unwrap();
        let pool = match db {
            Database::Sqlite(pool) => pool,
            _ => panic!("expected sqlite"),
        };
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM things")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(row.0, 0);
    }
}
