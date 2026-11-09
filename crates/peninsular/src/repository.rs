//! Repository trait and default SQLx implementation.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::db::{Database, DbError};
use crate::model::Model;

/// A repository exposes CRUD operations for a [`Model`] type.
///
/// Controllers interact with the database through this trait rather than
/// calling model methods directly.
#[allow(async_fn_in_trait)]
pub trait Repository<T: Model>: Send + Sync {
    /// Find a record by its primary key.
    async fn find_by_id(&mut self, id: T::Id) -> Result<Option<T>, DbError>;

    /// Return a paginated list of records.
    ///
    /// Passing `None` returns every record without a `LIMIT` clause.
    async fn find_all(
        &mut self,
        pagination: Option<Pagination>,
    ) -> Result<Paginated<Vec<T>>, DbError>;

    /// Insert a new record, updating the model's generated primary key.
    async fn insert(&mut self, model: &mut T) -> Result<(), DbError>;

    /// Update an existing record by primary key.
    async fn update(&mut self, model: &T) -> Result<(), DbError>;

    /// Delete a record by primary key.
    async fn delete(&mut self, model: &T) -> Result<(), DbError>;

    /// Return the total number of records in the table.
    async fn count(&mut self) -> Result<i64, DbError>;
}

/// Pagination parameters for [`Repository::find_all`].
///
/// Both `page` and `per_page` are required; callers that want the configured
/// default page size should read it from [`crate::config::Config::default_per_page`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    /// Page number, starting at 1.
    pub page: u32,

    /// Number of records per page.
    pub per_page: u32,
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
type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Default SQLx repository for SQLite.
///
/// Holds a borrow of the shared [`Database`] handle. In M1 this implementation
/// only supports SQLite; attempting to use it with Postgres returns
/// [`DbError::UnsupportedOperation`].
pub struct SqlxRepository<'db, T: SqlxModel> {
    db: &'db Database,
    _phantom: PhantomData<T>,
}

impl<'db, T: SqlxModel> SqlxRepository<'db, T> {
    /// Create a new repository backed by the given database handle.
    pub fn new(db: &'db Database) -> Self {
        Self {
            db,
            _phantom: PhantomData,
        }
    }

    /// Run a single-model transaction.
    ///
    /// The closure receives a [`SqlxTxRepository`] that executes every query
    /// inside the same transaction. If the closure returns `Err`, the
    /// transaction is rolled back.
    ///
    /// The closure must box its returned future so the borrow of the
    /// transaction repository is correctly captured:
    ///
    /// ```ignore
    /// repo.transaction(|tx| Box::pin(async move {
    ///     tx.insert(&mut model).await?;
    ///     Ok(())
    /// })).await
    /// ```
    ///
    /// Multi-model transactions are intentionally not supported in M1.
    pub async fn transaction<F, R>(&mut self, f: F) -> Result<R, DbError>
    where
        F: for<'tx> FnOnce(&'tx mut SqlxTxRepository<'tx, T>) -> BoxFuture<'tx, Result<R, DbError>>,
    {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let mut tx = pool.begin().await?;
        let mut tx_repo = SqlxTxRepository::new(&mut tx);

        let result = f(&mut tx_repo).await;
        if result.is_ok() {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }

        result
    }
}

#[allow(async_fn_in_trait)]
impl<T: SqlxModel> Repository<T> for SqlxRepository<'_, T> {
    async fn find_by_id(&mut self, id: T::Id) -> Result<Option<T>, DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let sql = select_sql::<T>();
        let row = sqlx::query_as::<_, T>(&sql)
            .bind(id)
            .fetch_optional(pool)
            .await?;

        Ok(row)
    }

    async fn find_all(
        &mut self,
        pagination: Option<Pagination>,
    ) -> Result<Paginated<Vec<T>>, DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let total = self.count().await?;

        let items = if let Some(pagination) = pagination {
            let offset = (pagination.page.saturating_sub(1)) * pagination.per_page;
            let sql = select_all_paginated_sql::<T>();
            sqlx::query_as::<_, T>(&sql)
                .bind(pagination.per_page)
                .bind(offset)
                .fetch_all(pool)
                .await?
        } else {
            let sql = select_all_sql::<T>();
            sqlx::query_as::<_, T>(&sql).fetch_all(pool).await?
        };

        let (page, per_page) = match pagination {
            Some(p) => (p.page, p.per_page),
            None => (1, items.len().max(1) as u32),
        };

        Ok(Paginated {
            items,
            total,
            page,
            per_page,
        })
    }

    async fn insert(&mut self, model: &mut T) -> Result<(), DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let sql = insert_sql::<T>();
        let query = sqlx::query(&sql);
        let query = model.bind_for_insert(query);
        let result = query.execute(pool).await?;
        model.set_generated_id(result.last_insert_rowid());

        Ok(())
    }

    async fn update(&mut self, model: &T) -> Result<(), DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let sql = update_sql::<T>();
        let query = sqlx::query(&sql);
        let query = model.bind_for_update(query);
        query.bind(model.id()).execute(pool).await?;

        Ok(())
    }

    async fn delete(&mut self, model: &T) -> Result<(), DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let sql = delete_sql::<T>();
        sqlx::query(&sql).bind(model.id()).execute(pool).await?;

        Ok(())
    }

    async fn count(&mut self) -> Result<i64, DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let sql = count_sql::<T>();
        let (count,) = sqlx::query_as::<_, (i64,)>(&sql).fetch_one(pool).await?;

        Ok(count)
    }
}

/// A transaction context that can spawn repositories for any model type.
///
/// Passed to the closure given to [`crate::ControllerContext::transaction`] and
/// [`SqlxRepository::transaction`]. In M1 this only supports SQLite.
pub struct SqlxTransaction<'tx> {
    tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>,
}

impl<'tx> SqlxTransaction<'tx> {
    /// Create a new transaction context from an active SQLx transaction.
    pub(crate) fn new(tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>) -> Self {
        Self { tx }
    }

    /// Return a repository for the given model type backed by this transaction.
    ///
    /// Because the repository borrows the transaction mutably, only one
    /// repository can be held at a time. For multi-model work, prefer the
    /// inherent methods [`insert`](Self::insert), [`find_by_id`](Self::find_by_id),
    /// etc., which create short-lived repositories automatically.
    pub fn repository<T: SqlxModel>(&mut self) -> SqlxTxRepository<'_, T> {
        SqlxTxRepository::new(self.tx)
    }

    /// Find a record by its primary key inside this transaction.
    pub async fn find_by_id<T: SqlxModel>(&mut self, id: T::Id) -> Result<Option<T>, DbError> {
        self.repository::<T>().find_by_id(id).await
    }

    /// Return a paginated list of records inside this transaction.
    pub async fn find_all<T: SqlxModel>(
        &mut self,
        pagination: Option<Pagination>,
    ) -> Result<Paginated<Vec<T>>, DbError> {
        self.repository::<T>().find_all(pagination).await
    }

    /// Insert a new record inside this transaction.
    pub async fn insert<T: SqlxModel>(&mut self, model: &mut T) -> Result<(), DbError> {
        self.repository::<T>().insert(model).await
    }

    /// Update an existing record inside this transaction.
    pub async fn update<T: SqlxModel>(&mut self, model: &T) -> Result<(), DbError> {
        self.repository::<T>().update(model).await
    }

    /// Delete a record inside this transaction.
    pub async fn delete<T: SqlxModel>(&mut self, model: &T) -> Result<(), DbError> {
        self.repository::<T>().delete(model).await
    }

    /// Return the total number of records inside this transaction.
    pub async fn count<T: SqlxModel>(&mut self) -> Result<i64, DbError> {
        self.repository::<T>().count().await
    }
}

/// A repository that executes queries against a single SQLx transaction.
///
/// Returned by [`SqlxRepository::transaction`] and
/// [`SqlxTransaction::repository`]. In M1 this type is only available for
/// SQLite and only supports the same model as the parent repository.
pub struct SqlxTxRepository<'tx, T: SqlxModel> {
    tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>,
    _phantom: PhantomData<T>,
}

impl<'tx, T: SqlxModel> SqlxTxRepository<'tx, T> {
    /// Create a new transaction repository from an active SQLx transaction.
    fn new(tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>) -> Self {
        Self {
            tx,
            _phantom: PhantomData,
        }
    }
}

impl<T: SqlxModel> SqlxTxRepository<'_, T> {
    /// Find a record by its primary key.
    pub async fn find_by_id(&mut self, id: T::Id) -> Result<Option<T>, DbError> {
        let sql = select_sql::<T>();
        let row = sqlx::query_as::<_, T>(&sql)
            .bind(id)
            .fetch_optional(&mut **self.tx)
            .await?;

        Ok(row)
    }

    /// Return a paginated list of records.
    pub async fn find_all(
        &mut self,
        pagination: Option<Pagination>,
    ) -> Result<Paginated<Vec<T>>, DbError> {
        let total = self.count().await?;

        let items = if let Some(pagination) = pagination {
            let offset = (pagination.page.saturating_sub(1)) * pagination.per_page;
            let sql = select_all_paginated_sql::<T>();
            sqlx::query_as::<_, T>(&sql)
                .bind(pagination.per_page)
                .bind(offset)
                .fetch_all(&mut **self.tx)
                .await?
        } else {
            let sql = select_all_sql::<T>();
            sqlx::query_as::<_, T>(&sql)
                .fetch_all(&mut **self.tx)
                .await?
        };

        let (page, per_page) = match pagination {
            Some(p) => (p.page, p.per_page),
            None => (1, items.len().max(1) as u32),
        };

        Ok(Paginated {
            items,
            total,
            page,
            per_page,
        })
    }

    /// Insert a new record, updating the model's generated primary key.
    pub async fn insert(&mut self, model: &mut T) -> Result<(), DbError> {
        let sql = insert_sql::<T>();
        let query = sqlx::query(&sql);
        let query = model.bind_for_insert(query);
        let result = query.execute(&mut **self.tx).await?;
        model.set_generated_id(result.last_insert_rowid());

        Ok(())
    }

    /// Update an existing record by primary key.
    pub async fn update(&mut self, model: &T) -> Result<(), DbError> {
        let sql = update_sql::<T>();
        let query = sqlx::query(&sql);
        let query = model.bind_for_update(query);
        query.bind(model.id()).execute(&mut **self.tx).await?;

        Ok(())
    }

    /// Delete a record by primary key.
    pub async fn delete(&mut self, model: &T) -> Result<(), DbError> {
        let sql = delete_sql::<T>();
        sqlx::query(&sql)
            .bind(model.id())
            .execute(&mut **self.tx)
            .await?;

        Ok(())
    }

    /// Return the total number of records in the table.
    pub async fn count(&mut self) -> Result<i64, DbError> {
        let sql = count_sql::<T>();
        let (count,) = sqlx::query_as::<_, (i64,)>(&sql)
            .fetch_one(&mut **self.tx)
            .await?;

        Ok(count)
    }
}

fn select_sql<T: Model>() -> String {
    format!(
        "SELECT {} FROM {} WHERE {} = ?1",
        T::COLUMNS.join(", "),
        T::TABLE_NAME,
        T::PRIMARY_KEY
    )
}

fn select_all_sql<T: Model>() -> String {
    format!("SELECT {} FROM {}", T::COLUMNS.join(", "), T::TABLE_NAME)
}

fn select_all_paginated_sql<T: Model>() -> String {
    format!(
        "SELECT {} FROM {} LIMIT ?1 OFFSET ?2",
        T::COLUMNS.join(", "),
        T::TABLE_NAME
    )
}

fn insert_sql<T: Model>() -> String {
    let columns = T::NON_PK_COLUMNS.join(", ");
    let placeholders = (1..=T::NON_PK_COLUMNS.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        "INSERT INTO {} ({columns}) VALUES ({placeholders})",
        T::TABLE_NAME
    )
}

fn update_sql<T: Model>() -> String {
    let assignments = T::NON_PK_COLUMNS
        .iter()
        .enumerate()
        .map(|(index, column)| format!("{column} = ?{}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        "UPDATE {} SET {assignments} WHERE {} = ?{}",
        T::TABLE_NAME,
        T::PRIMARY_KEY,
        T::NON_PK_COLUMNS.len() + 1
    )
}

fn delete_sql<T: Model>() -> String {
    format!(
        "DELETE FROM {} WHERE {} = ?1",
        T::TABLE_NAME,
        T::PRIMARY_KEY
    )
}

fn count_sql<T: Model>() -> String {
    format!("SELECT COUNT(*) FROM {}", T::TABLE_NAME)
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

        let all = repo.find_all(None).await.unwrap();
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

        let page = repo
            .find_all(Some(Pagination {
                page: 1,
                per_page: 2,
            }))
            .await
            .unwrap();

        assert_eq!(page.items.len(), 2);
        assert_eq!(page.total, 3);
        assert_eq!(page.page, 1);
        assert_eq!(page.per_page, 2);

        let page = repo
            .find_all(Some(Pagination {
                page: 2,
                per_page: 2,
            }))
            .await
            .unwrap();

        assert_eq!(page.items.len(), 1);
        assert_eq!(page.page, 2);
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
