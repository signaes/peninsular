//! Migration discovery, bookkeeping, and execution.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::db::{Database, DbError};

#[derive(Debug)]
pub(crate) struct Migration {
    pub(crate) version: i64,
    pub(crate) name: String,
    pub(crate) path: PathBuf,
}

/// Run pending migrations from `project_root/migrations/<dialect>/`.
pub(crate) async fn run_migrations(
    db: &Database,
    project_root: impl AsRef<Path>,
) -> Result<(), DbError> {
    let migrations_dir = project_root
        .as_ref()
        .join("migrations")
        .join(db.dialect().migrations_dir());

    if !migrations_dir.exists() {
        return Ok(());
    }

    ensure_migrations_table(db).await?;
    let applied = applied_versions(db).await?;
    let migrations = discover_migrations(&migrations_dir)?;

    for migration in migrations {
        if applied.contains(&migration.version) {
            continue;
        }

        apply_migration(db, &migration).await?;
    }

    Ok(())
}

pub(crate) async fn ensure_migrations_table(db: &Database) -> Result<(), DbError> {
    let sql = "CREATE TABLE IF NOT EXISTS __peninsular_migrations (
        version INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    )";

    match db {
        Database::Sqlite(pool) => {
            sqlx::raw_sql(sql).execute(pool).await?;
        }
        Database::Postgres(pool) => {
            sqlx::raw_sql(sql).execute(pool).await?;
        }
    }

    Ok(())
}

pub(crate) async fn applied_versions(db: &Database) -> Result<HashSet<i64>, DbError> {
    let sql = "SELECT version FROM __peninsular_migrations";

    let rows = match db {
        Database::Sqlite(pool) => sqlx::query_as::<_, (i64,)>(sql).fetch_all(pool).await?,
        Database::Postgres(pool) => sqlx::query_as::<_, (i64,)>(sql).fetch_all(pool).await?,
    };

    Ok(rows.into_iter().map(|row| row.0).collect())
}

fn discover_migrations(dir: &Path) -> Result<Vec<Migration>, DbError> {
    let mut entries = Vec::new();

    for entry in std::fs::read_dir(dir)
        .map_err(|err| DbError::MigrationIo(dir.display().to_string(), err))?
    {
        let entry = entry.map_err(|err| DbError::MigrationIo(dir.display().to_string(), err))?;
        let path = entry.path();

        if path.extension().and_then(|ext| ext.to_str()) != Some("sql") {
            continue;
        }

        let file_stem = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or_else(|| DbError::InvalidMigrationVersion(path.display().to_string()))?
            .to_string();

        let (version, name) = parse_migration_name(&file_stem, &path)?;

        entries.push(Migration {
            version,
            name,
            path,
        });
    }

    entries.sort_by_key(|migration| migration.version);

    for pair in entries.windows(2) {
        if pair[0].version == pair[1].version {
            return Err(DbError::DuplicateMigrationVersion(pair[0].version));
        }
    }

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

async fn apply_migration(db: &Database, migration: &Migration) -> Result<(), DbError> {
    let sql = std::fs::read_to_string(&migration.path)
        .map_err(|err| DbError::MigrationIo(migration.path.display().to_string(), err))?;

    match db {
        Database::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;

            sqlx::raw_sql(&sql)
                .execute(&mut *transaction)
                .await
                .map_err(|err| DbError::MigrationFailed(migration.name.clone(), err))?;

            sqlx::query("INSERT INTO __peninsular_migrations (version, name) VALUES (?, ?)")
                .bind(migration.version)
                .bind(&migration.name)
                .execute(&mut *transaction)
                .await?;

            transaction.commit().await?;
        }
        Database::Postgres(pool) => {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_migration_name_accepts_versions_and_rejects_bad_stems() {
        let path = Path::new("001_create_users.sql");

        let (version, name) = parse_migration_name("001_create_users", path).unwrap();
        assert_eq!(version, 1);
        assert_eq!(name, "create_users");

        assert!(matches!(
            parse_migration_name("001create", Path::new("001create.sql")),
            Err(DbError::InvalidMigrationVersion(_))
        ));
        assert!(matches!(
            parse_migration_name("abc_bad", Path::new("abc_bad.sql")),
            Err(DbError::InvalidMigrationVersion(_))
        ));
        assert!(matches!(
            parse_migration_name("001", Path::new("001.sql")),
            Err(DbError::InvalidMigrationVersion(_))
        ));
    }
}
