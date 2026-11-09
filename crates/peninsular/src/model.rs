//! Model trait and CRUD helpers.

use crate::db::{Database, DbError};

/// A Peninsular model with CRUD operations.
///
/// The `#[derive(CrudModel)]` macro from `peninsular-macros` generates this
/// trait for structs annotated with `#[table = "..."]` and a
/// `#[primary_key]` field.
#[allow(async_fn_in_trait)]
pub trait Model: Sized + Send + Sync {
    /// The name of the database table.
    const TABLE_NAME: &'static str;

    /// The primary key column name.
    const PRIMARY_KEY: &'static str;

    /// Primary key type.
    type Id: Send + Sync + Clone;

    /// Return the model's primary key.
    fn id(&self) -> Self::Id;

    /// Set the model's primary key, used after insertion.
    fn set_id(&mut self, id: Self::Id);

    /// Find a record by its primary key.
    async fn find_by_id(db: &Database, id: Self::Id) -> Result<Option<Self>, DbError>;

    /// Return all records.
    async fn find_all(db: &Database) -> Result<Vec<Self>, DbError>;

    /// Insert this record, updating `id` with the generated key.
    async fn insert(&mut self, db: &Database) -> Result<(), DbError>;

    /// Update this record by primary key.
    async fn update(&self, db: &Database) -> Result<(), DbError>;

    /// Delete this record by primary key.
    async fn delete(&self, db: &Database) -> Result<(), DbError>;
}

/// Errors specific to model operations.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// The requested record was not found.
    #[error("record not found")]
    NotFound,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, peninsular_macros::CrudModel)]
    #[table = "users"]
    struct User {
        #[primary_key]
        id: i64,
        name: String,
        email: String,
    }

    fn temp_db_path(dir: &tempfile::TempDir) -> String {
        format!("sqlite:{}", dir.path().join("test.db").display())
    }

    async fn sqlite_pool(db: &Database) -> &sqlx::SqlitePool {
        match db {
            Database::Sqlite(pool) => pool,
            _ => panic!("expected sqlite database"),
        }
    }

    #[tokio::test]
    #[serial]
    async fn crud_model_inserts_and_finds() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut user = User {
            id: 0,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        user.insert(&db).await.unwrap();
        assert_eq!(user.id, 1);

        let found = User::find_by_id(&db, 1).await.unwrap();
        assert_eq!(found, Some(user));

        let all = User::find_all(&db).await.unwrap();
        assert_eq!(all.len(), 1);
    }

    #[tokio::test]
    #[serial]
    async fn crud_model_updates_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut user = User {
            id: 0,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        user.insert(&db).await.unwrap();

        let user = User {
            id: 1,
            name: "Grace".to_string(),
            email: "grace@example.com".to_string(),
        };

        user.update(&db).await.unwrap();

        let found = User::find_by_id(&db, 1).await.unwrap().unwrap();
        assert_eq!(found.name, "Grace");

        user.delete(&db).await.unwrap();

        let found = User::find_by_id(&db, 1).await.unwrap();
        assert!(found.is_none());
    }
}
