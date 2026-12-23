//! Repository trait and default SQLx implementation.

use std::future::Future;
use std::pin::Pin;

use crate::model::Model;

mod query;
mod sql;
mod sqlx_repo;
mod tx;

pub use query::{Direction, Filter, FilterValue, Order, Pagination, Query};
pub use sqlx_repo::SqlxRepository;
pub use tx::{SqlxTransaction, SqlxTxRepository};

use crate::db::DbError;

/// A repository exposes CRUD operations for a [`Model`] type.
///
/// Controllers interact with the database through this trait rather than
/// calling model methods directly.
pub trait Repository<T: Model>: Send + Sync {
    /// Find a record by its primary key.
    fn find_by_id(&mut self, id: T::Id) -> impl Future<Output = Result<Option<T>, DbError>> + Send;

    /// Return a paginated list of records matching the given [`Query`].
    ///
    /// Use [`Query::all`] to return every record without a `LIMIT` clause, or
    /// [`Query::paginated`] to request a single page.
    fn find_all(
        &mut self,
        query: Query,
    ) -> impl Future<Output = Result<Paginated<Vec<T>>, DbError>> + Send;

    /// Insert a new record, updating the model's generated primary key.
    fn insert(&mut self, model: &mut T) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Update an existing record by primary key.
    fn update(&mut self, model: &T) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Delete a record by primary key.
    fn delete(&mut self, model: &T) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Return the total number of records in the table.
    fn count(&mut self) -> impl Future<Output = Result<i64, DbError>> + Send;

    /// Return the total number of records matching the given [`Query`].
    fn count_with_query(
        &mut self,
        query: &Query,
    ) -> impl Future<Output = Result<i64, DbError>> + Send;
}

/// A paginated collection of items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paginated<T> {
    /// The items on the current page.
    pub items: T,

    /// Total number of records across all pages.
    pub total: i64,

    /// Current page number.
    pub page: u32,

    /// Number of records per page.
    pub per_page: u32,
}

/// SQLx-specific model helpers used by [`SqlxRepository`].
///
/// The `#[derive(CrudModel)]` macro generates this trait. It is SQLite-specific
/// in M1; a Postgres counterpart will be added when multi-dialect support lands.
pub trait SqlxModel:
    Model<Id = i64> + Unpin + for<'r> sqlx::FromRow<'r, sqlx::sqlite::SqliteRow> + Send + Sync
{
    /// Bind non-primary-key field values for an `INSERT` statement.
    fn bind_for_insert<'q, 's: 'q>(
        &'s self,
        query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
    ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>;

    /// Bind non-primary-key field values for an `UPDATE` statement.
    fn bind_for_update<'q, 's: 'q>(
        &'s self,
        query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
    ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>;

    /// Set the primary key from a generated SQLite `last_insert_rowid()`.
    fn set_generated_id(&mut self, id: i64);
}

/// A boxed future borrowing from a transaction context.
pub(crate) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[cfg(test)]
mod tests {
    use serial_test::serial;

    use super::*;
    use crate::db::Database;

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
    async fn repository_inserts_and_finds() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        let mut user = User {
            id: 0,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        repo.insert(&mut user).await.unwrap();
        assert_eq!(user.id, 1);

        let found = repo.find_by_id(1).await.unwrap();
        assert_eq!(found, Some(user));

        let all = repo.find_all(Query::all()).await.unwrap();
        assert_eq!(all.items.len(), 1);
        assert_eq!(all.total, 1);
    }

    #[tokio::test]
    #[serial]
    async fn repository_updates_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        let mut user = User {
            id: 0,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        repo.insert(&mut user).await.unwrap();

        let user = User {
            id: 1,
            name: "Grace".to_string(),
            email: "grace@example.com".to_string(),
        };

        repo.update(&user).await.unwrap();

        let found = repo.find_by_id(1).await.unwrap().unwrap();
        assert_eq!(found.name, "Grace");

        repo.delete(&user).await.unwrap();

        let found = repo.find_by_id(1).await.unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    #[serial]
    async fn repository_counts_records() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        assert_eq!(repo.count().await.unwrap(), 0);

        let mut user = User {
            id: 0,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };
        repo.insert(&mut user).await.unwrap();

        assert_eq!(repo.count().await.unwrap(), 1);
    }

    #[tokio::test]
    #[serial]
    async fn repository_paginates_records() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        for name in ["Ada", "Grace", "Alan"] {
            let mut user = User {
                id: 0,
                name: name.to_string(),
                email: format!("{name}@example.com"),
            };
            repo.insert(&mut user).await.unwrap();
        }

        let page = repo.find_all(Query::paginated(1, 2)).await.unwrap();

        assert_eq!(page.items.len(), 2);
        assert_eq!(page.total, 3);
        assert_eq!(page.page, 1);
        assert_eq!(page.per_page, 2);

        let page = repo.find_all(Query::paginated(2, 2)).await.unwrap();

        assert_eq!(page.items.len(), 1);
        assert_eq!(page.page, 2);
    }

    #[tokio::test]
    #[serial]
    async fn repository_filters_and_orders_records() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        for (name, email) in [
            ("Ada", "ada@example.com"),
            ("Grace", "grace@test.com"),
            ("Alan", "alan@example.com"),
        ] {
            let mut user = User {
                id: 0,
                name: name.to_string(),
                email: email.to_string(),
            };
            repo.insert(&mut user).await.unwrap();
        }

        let page = repo
            .find_all(
                Query::all()
                    .filter(Filter::like("email", "%@example.com%"))
                    .order_by("name", Direction::Asc),
            )
            .await
            .unwrap();

        assert_eq!(page.items.len(), 2);
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].name, "Ada");
        assert_eq!(page.items[1].name, "Alan");

        let page = repo
            .find_all(Query::all().filter(Filter::eq("name", "Grace")))
            .await
            .unwrap();

        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].email, "grace@test.com");
    }

    #[tokio::test]
    #[serial]
    async fn repository_rolls_back_failed_single_model_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);
        let result: Result<(), DbError> = repo
            .transaction(|tx| {
                Box::pin(async move {
                    let mut user = User {
                        id: 0,
                        name: "Ada".to_string(),
                        email: "ada@example.com".to_string(),
                    };
                    tx.insert(&mut user).await?;
                    Err(DbError::UnsupportedOperation)
                })
            })
            .await;

        assert!(result.is_err());
        assert_eq!(repo.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn repository_returns_unsupported_operation_for_postgres() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let mut repo = SqlxRepository::<User>::new(&db);
        let mut user = User {
            id: 1,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        assert!(matches!(
            repo.find_by_id(1).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.find_all(Query::all()).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.insert(&mut user).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.update(&user).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.delete(&user).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.count().await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            repo.count_with_query(&Query::all()).await,
            Err(DbError::UnsupportedOperation)
        ));
        let result: Result<(), DbError> = repo.transaction(|_| Box::pin(async { Ok(()) })).await;
        assert!(matches!(result, Err(DbError::UnsupportedOperation)));
    }

    #[tokio::test]
    #[serial]
    async fn repository_runs_single_model_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(&temp_db_path(&dir)).await.unwrap();

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
        )
        .execute(sqlite_pool(&db).await)
        .await
        .unwrap();

        let mut repo = SqlxRepository::<User>::new(&db);

        repo.transaction(|tx| {
            Box::pin(async move {
                let mut user = User {
                    id: 0,
                    name: "Ada".to_string(),
                    email: "ada@example.com".to_string(),
                };
                tx.insert(&mut user).await?;

                let found = tx.find_by_id(1).await?;
                assert!(found.is_some());

                Ok(())
            })
        })
        .await
        .unwrap();

        assert_eq!(repo.count().await.unwrap(), 1);
    }
}
