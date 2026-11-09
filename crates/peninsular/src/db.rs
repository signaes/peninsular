//! Database connection and migration support.

use std::path::{Path, PathBuf};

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
                let options = sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(url.trim_start_matches("sqlite:"))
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

    /// Run pending migrations from `migrations_dir/<dialect>/`.
    /// Run pending migrations from `project_root/migrations/<dialect>/`.
    pub async fn run_migrations(&self, project_root: impl AsRef<Path>) -> Result<(), DbError> {
        let migrations_dir = project_root
            .as_ref()
            .join("migrations")
            .join(self.dialect().migrations_dir());

        if !migrations_dir.exists() {
            return Ok(());
        }

        self.ensure_migrations_table().await?;
        let applied = self.applied_versions().await?;
        let migrations = self.discover_migrations(&migrations_dir)?;

        for migration in migrations {
            if applied.contains(&migration.version) {
                continue;
            }

            self.apply_migration(&migration).await?;
        }

        Ok(())
    }

    async fn ensure_migrations_table(&self) -> Result<(), DbError> {
        let sql = "CREATE TABLE IF NOT EXISTS __peninsular_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )";

        match self {
            Self::Sqlite(pool) => {
                sqlx::raw_sql(sql).execute(pool).await?;
            }
            Self::Postgres(pool) => {
                sqlx::raw_sql(sql).execute(pool).await?;
            }
        }

        Ok(())
    }

    async fn applied_versions(&self) -> Result<std::collections::HashSet<i64>, DbError> {
        let sql = "SELECT version FROM __peninsular_migrations";

        let rows = match self {
            Self::Sqlite(pool) => sqlx::query_as::<_, (i64,)>(sql).fetch_all(pool).await?,
            Self::Postgres(pool) => sqlx::query_as::<_, (i64,)>(sql).fetch_all(pool).await?,
        };

        Ok(rows.into_iter().map(|row| row.0).collect())
    }

    fn discover_migrations(&self, dir: &Path) -> Result<Vec<Migration>, DbError> {
        let mut entries = Vec::new();

        for entry in std::fs::read_dir(dir)
            .map_err(|err| DbError::MigrationIo(dir.display().to_string(), err))?
        {
            let entry =
                entry.map_err(|err| DbError::MigrationIo(dir.display().to_string(), err))?;
            let path = entry.path();

            if path.extension().and_then(|ext| ext.to_str()) != Some("sql") {
                continue;
            }

            let file_stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or_else(|| DbError::InvalidMigrationVersion(path.display().to_string()))?
                .to_string();

            let (version, name) = Self::parse_migration_name(&file_stem, &path)?;

            entries.push(Migration {
                version,
                name,
                path,
            });
        }

        entries.sort_by_key(|migration| migration.version);

        Ok(entries)
    }

    fn parse_migration_name(stem: &str, path: &Path) -> Result<(i64, String), DbError> {
        let (num, rest) = stem
            .split_once('_')
            .ok_or_else(|| DbError::InvalidMigrationVersion(path.display().to_string()))?;

        let version = num
            .parse::<i64>()
            .map_err(|_| DbError::InvalidMigrationVersion(path.display().to_string()))?;

        Ok((version, rest.to_string()))
    }

    async fn apply_migration(&self, migration: &Migration) -> Result<(), DbError> {
        let sql = std::fs::read_to_string(&migration.path)
            .map_err(|err| DbError::MigrationIo(migration.path.display().to_string(), err))?;

        match self {
            Self::Sqlite(pool) => {
                sqlx::raw_sql(&sql)
                    .execute(pool)
                    .await
                    .map_err(|err| DbError::MigrationFailed(migration.name.clone(), err))?;

                sqlx::query("INSERT INTO __peninsular_migrations (version, name) VALUES (?, ?)")
                    .bind(migration.version)
                    .bind(&migration.name)
                    .execute(pool)
                    .await?;
            }
            Self::Postgres(pool) => {
                let mut transaction = pool.begin().await?;

                sqlx::raw_sql(&sql)
                    .execute(&mut *transaction)
                    .await
                    .map_err(|err| DbError::MigrationFailed(migration.name.clone(), err))?;

                sqlx::query("INSERT INTO __peninsular_migrations (version, name) VALUES ($1, $2)")
                    .bind(migration.version)
                    .bind(&migration.name)
                    .execute(&mut *transaction)
                    .await?;

                transaction.commit().await?;
            }
        }

        Ok(())
    }
}

#[derive(Debug)]
struct Migration {
    version: i64,
    name: String,
    path: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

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
