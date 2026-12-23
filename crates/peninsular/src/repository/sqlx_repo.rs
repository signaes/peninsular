//! Default SQLite repository implementation.

use std::marker::PhantomData;

use crate::db::{Database, DbError};
use crate::repository::sql::{
    build_select_sql, count_sql, count_sql_with_query, delete_sql, insert_sql, select_sql,
    update_sql,
};
use crate::repository::{BoxFuture, Paginated, Query, Repository, SqlxModel, SqlxTxRepository};

/// Default SQLx repository for SQLite.
///
/// Holds a borrow of the shared [`Database`](crate::db::Database) handle. In M1
/// this implementation only supports SQLite; attempting to use it with Postgres
/// returns [`DbError::UnsupportedOperation`].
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
    pub async fn transaction<F, R>(&mut self, f: F) -> Result<R, DbError>
    where
        F: for<'tx> FnOnce(&'tx mut SqlxTxRepository<'tx, T>) -> BoxFuture<'tx, Result<R, DbError>>,
    {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let mut tx = pool.begin().await?;
        let mut tx_repo = SqlxTxRepository::new(&mut tx);

        match f(&mut tx_repo).await {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(err) => {
                if let Err(rollback_err) = tx.rollback().await {
                    tracing::error!(error = %rollback_err, "transaction rollback failed");
                }

                Err(err)
            }
        }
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

    async fn find_all(&mut self, query: Query) -> Result<Paginated<Vec<T>>, DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let total = self.count_with_query(&query).await?;
        let (sql, args) = build_select_sql::<T>(&query);

        let items = sqlx::query_as_with::<_, T, _>(&sql, args)
            .fetch_all(pool)
            .await?;

        let (page, per_page) = match query.pagination {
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

    async fn count_with_query(&mut self, query: &Query) -> Result<i64, DbError> {
        let Database::Sqlite(pool) = self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let (sql, args) = count_sql_with_query::<T>(query);
        let (count,) = sqlx::query_as_with::<_, (i64,), _>(&sql, args)
            .fetch_one(pool)
            .await?;

        Ok(count)
    }
}
