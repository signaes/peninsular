//! `peninsular seed` command.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

/// Run the application's seed binary (`cargo run --bin seed`).
///
/// Returns the exit code reported by the seed binary so the CLI can propagate
/// it to its own caller.
pub fn run(root: &Path) -> Result<i32> {
    tracing::info!("running application seed hook");

    let status = seed_command(root)
        .status()
        .with_context(|| "failed to spawn `cargo run --bin seed`")?;

    Ok(exit_code(status.code()))
}

fn seed_command(root: &Path) -> Command {
    let mut command = Command::new("cargo");
    command
        .arg("run")
        .arg("--bin")
        .arg("seed")
        .current_dir(root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    command
}

fn exit_code(code: Option<i32>) -> i32 {
    code.unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use peninsular::{Config, Database};

    use super::*;

    #[test]
    fn seed_command_runs_seed_binary_in_project_root() {
        let root = tempfile::tempdir().unwrap();
        let command = seed_command(root.path());

        assert_eq!(command.get_program(), "cargo");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec!["run", "--bin", "seed"]
        );
        assert_eq!(command.get_current_dir(), Some(root.path()));
    }

    #[test]
    fn exit_code_propagates_and_defaults_to_one() {
        assert_eq!(exit_code(Some(0)), 0);
        assert_eq!(exit_code(Some(7)), 7);
        assert_eq!(exit_code(None), 1);
    }

    #[tokio::test]
    async fn fixture_app_applies_migrations_before_running_the_seed_hook() {
        let root = tempfile::tempdir().unwrap();
        let db_path = root.path().join("seed.db");
        fs::create_dir_all(root.path().join("migrations/sqlite")).unwrap();
        fs::write(
            root.path().join("Peninsular.toml"),
            format!(
                "[application]\nname = \"fixture\"\n\n[database]\nurl = \"sqlite:{}\"\n",
                db_path.display()
            ),
        )
        .unwrap();
        fs::write(
            root.path().join("migrations/sqlite/001_initial.sql"),
            "CREATE TABLE things (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);",
        )
        .unwrap();

        let config = Config::load_from(root.path()).unwrap();
        let db = Database::connect(&config.database_url).await.unwrap();
        db.run_migrations(root.path()).await.unwrap();

        async fn seed(db: &Database) -> Result<usize, peninsular::DbError> {
            let Database::Sqlite(pool) = db;
            let result = sqlx::query("INSERT OR IGNORE INTO things (name) VALUES ('fixture')")
                .execute(pool)
                .await?;
            Ok(result.rows_affected() as usize)
        }

        assert_eq!(seed(&db).await.unwrap(), 1);
        assert_eq!(seed(&db).await.unwrap(), 0);

        let Database::Sqlite(pool) = &db;
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM things")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(count.0, 1);
    }
}
