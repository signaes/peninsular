//! Database connection and migration support.

use std::path::Path;

mod migrations;

/// Supported SQL dialects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// SQLite dialect.
    Sqlite,

    /// PostgreSQL dialect.
    Postgres,
}

impl Dialect {
    /// Detect the dialect from a database URL scheme.
    pub fn from_url(url: &str) -> Option<Self> {
        if url.starts_with("sqlite:") {
            Some(Self::Sqlite)
        } else if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            Some(Self::Postgres)
        } else {
            None
        }
    }

    /// Return the lowercase directory name for this dialect's migrations.
    pub fn migrations_dir(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
}

/// A database handle wrapping either a SQLite or Postgres pool.
#[derive(Debug, Clone)]
pub enum Database {
    /// SQLite connection pool.
    Sqlite(sqlx::SqlitePool),

    /// PostgreSQL connection pool.
    Postgres(sqlx::PgPool),
}

/// Errors that can occur while connecting or running migrations.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// SQLx error.
    #[error("sqlx error: {0}")]
    Sqlx(#[from] sqlx::Error),

    /// Unsupported database URL scheme.
    #[error("unsupported database url: {0}")]
    UnsupportedUrl(String),

    /// A migration failed to execute.
    #[error("migration {0} failed: {1}")]
    MigrationFailed(String, sqlx::Error),

    /// Failed to read a migration file.
    #[error("io error reading migration {0}: {1}")]
    MigrationIo(String, std::io::Error),

    /// A migration file has an invalid version prefix.
    #[error("migration {0} has an invalid version prefix")]
    InvalidMigrationVersion(String),

    /// Two migration files share the same version prefix.
    #[error("duplicate migration version: {0}")]
    DuplicateMigrationVersion(i64),

    /// Operation not supported for the current database dialect.
    #[error("operation not supported for the current database dialect")]
    UnsupportedOperation,
}

impl Database {
    /// Connect to a database using its URL and apply dialect-specific defaults.
    pub async fn connect(url: &str) -> Result<Self, DbError> {
        let dialect =
            Dialect::from_url(url).ok_or_else(|| DbError::UnsupportedUrl(url.to_string()))?;

        match dialect {
            Dialect::Sqlite => {
                let path = Path::new(url.trim_start_matches("sqlite:"));

                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|err| DbError::Sqlx(sqlx::Error::Io(err)))?;
                }

                let options = sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(path)
                    .pragma("journal_mode", "WAL")
                    .pragma("synchronous", "NORMAL")
                    .pragma("cache_size", "-64000")
                    .pragma("temp_store", "MEMORY")
                    .create_if_missing(true);

                let pool = sqlx::SqlitePool::connect_with(options).await?;

                Ok(Self::Sqlite(pool))
            }
            Dialect::Postgres => {
                let pool = sqlx::PgPool::connect(url).await?;

                Ok(Self::Postgres(pool))
            }
        }
    }

    /// Return the detected dialect.
    pub fn dialect(&self) -> Dialect {
        match self {
            Self::Sqlite(_) => Dialect::Sqlite,
            Self::Postgres(_) => Dialect::Postgres,
        }
    }

    /// Run pending migrations from `project_root/migrations/<dialect>/`.
    pub async fn run_migrations(&self, project_root: impl AsRef<Path>) -> Result<(), DbError> {
        migrations::run_migrations(self, project_root).await
    }

    /// Ensure the internal migrations tracking table exists.
    #[cfg(test)]
    async fn ensure_migrations_table(&self) -> Result<(), DbError> {
        migrations::ensure_migrations_table(self).await
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serial_test::serial;

    use super::*;

    fn temp_db_path(dir: &tempfile::TempDir) -> String {
        format!("sqlite:{}", dir.path().join("test.db").display())
    }

    fn write_migration(root: &Path, dialect: &str, name: &str, sql: &str) {
        let dir = root.join("migrations").join(dialect);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), sql).unwrap();
    }

    #[tokio::test]
    #[serial]
    async fn connect_creates_sqlite_pool() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();

        assert_eq!(db.dialect(), Dialect::Sqlite);

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(journal_mode.to_lowercase(), "wal");
    }

    #[tokio::test]
    #[serial]
    async fn ensure_migrations_table_creates_table() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();

        db.ensure_migrations_table().await.unwrap();

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '__peninsular_migrations'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(count, 1);
    }

    #[tokio::test]
    #[serial]
    async fn connect_rejects_unknown_url_and_creates_parent_dirs() {
        let err = Database::connect("mysql://localhost/app")
            .await
            .unwrap_err();
        assert!(matches!(err, DbError::UnsupportedUrl(_)));

        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", dir.path().join("nested/app.db").display());
        let db = Database::connect(&url).await.unwrap();

        assert_eq!(db.dialect(), Dialect::Sqlite);
        assert!(dir.path().join("nested").is_dir());

        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let bad_url = format!("sqlite:{}", blocker.join("app.db").display());
        assert!(matches!(
            Database::connect(&bad_url).await,
            Err(DbError::Sqlx(sqlx::Error::Io(_)))
        ));
        assert_eq!(Dialect::Postgres.migrations_dir(), "postgres");
    }

    #[tokio::test]
    async fn dialect_reports_postgres_for_lazy_pool() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );

        assert_eq!(db.dialect(), Dialect::Postgres);
    }

    #[tokio::test]
    async fn dialect_from_url_recognizes_schemes() {
        assert_eq!(Dialect::from_url("sqlite:./app.db"), Some(Dialect::Sqlite));
        assert_eq!(
            Dialect::from_url("postgres://localhost/app"),
            Some(Dialect::Postgres)
        );
        assert_eq!(
            Dialect::from_url("postgresql://localhost/app"),
            Some(Dialect::Postgres)
        );
        assert_eq!(Dialect::from_url("mysql://localhost/app"), None);
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_applies_sql_files_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        write_migration(
            root.path(),
            "sqlite",
            "001_create_users.sql",
            "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL);",
        );
        write_migration(
            root.path(),
            "sqlite",
            "002_add_email.sql",
            "ALTER TABLE users ADD COLUMN email TEXT;",
        );

        db.run_migrations(root.path()).await.unwrap();

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('users') ORDER BY cid")
                .fetch_all(&pool)
                .await
                .unwrap();

        assert_eq!(columns, vec!["id", "name", "email"]);
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_skips_already_applied() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        write_migration(
            root.path(),
            "sqlite",
            "001_create_users.sql",
            "CREATE TABLE users (id INTEGER PRIMARY KEY);",
        );

        db.run_migrations(root.path()).await.unwrap();
        db.run_migrations(root.path()).await.unwrap();

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM __peninsular_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(count, 1);
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_rolls_back_failed_sqlite_migration() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        write_migration(
            root.path(),
            "sqlite",
            "001_broken.sql",
            "CREATE TABLE broken (id INTEGER); INSERT INTO missing VALUES (1);",
        );

        let err = db.run_migrations(root.path()).await.unwrap_err();
        assert!(matches!(err, DbError::MigrationFailed(_, _)));

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let table_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'broken'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let applied_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM __peninsular_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(table_count, 0);
        assert_eq!(applied_count, 0);
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_rejects_duplicate_versions() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        write_migration(root.path(), "sqlite", "001_first.sql", "SELECT 1;");
        write_migration(root.path(), "sqlite", "001_second.sql", "SELECT 1;");

        let err = db.run_migrations(root.path()).await.unwrap_err();

        assert!(matches!(err, DbError::DuplicateMigrationVersion(1)));
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_rejects_invalid_version_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        write_migration(root.path(), "sqlite", "abc_bad.sql", "SELECT 1;");

        let err = db.run_migrations(root.path()).await.unwrap_err();

        assert!(matches!(err, DbError::InvalidMigrationVersion(_)));
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_ignores_non_sql_files_and_reports_unreadable_dir() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        write_migration(
            root.path(),
            "sqlite",
            "001_ok.sql",
            "CREATE TABLE ok (id INTEGER);",
        );
        std::fs::write(root.path().join("migrations/sqlite/README.txt"), "ignored").unwrap();

        db.run_migrations(root.path()).await.unwrap();

        let broken_root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(broken_root.path().join("migrations")).unwrap();
        std::fs::write(
            broken_root.path().join("migrations/sqlite"),
            "not a directory",
        )
        .unwrap();
        let err = db.run_migrations(broken_root.path()).await.unwrap_err();
        assert!(matches!(err, DbError::MigrationIo(_, _)));
    }

    #[tokio::test]
    #[serial]
    async fn run_migrations_no_op_when_dialect_folder_missing() {
        let dir = tempfile::tempdir().unwrap();
        let url = temp_db_path(&dir);
        let db = Database::connect(&url).await.unwrap();
        let root = tempfile::tempdir().unwrap();

        db.run_migrations(root.path()).await.unwrap();

        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite pool");
        };

        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '__peninsular_migrations'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(count, 0);
    }
}
