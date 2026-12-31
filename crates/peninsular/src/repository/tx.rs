//! SQLx transaction context and transaction-bound repository.

use std::marker::PhantomData;

use crate::db::DbError;
use crate::repository::sql::{
    build_select_sql, count_sql, count_sql_with_query, delete_sql, insert_sql, select_sql,
    update_sql,
};
use crate::repository::{Paginated, Query, SqlxModel};

/// A transaction context that can spawn repositories for any model type.
///
/// Passed to the closure given to [`crate::ControllerContext::transaction`] and
/// [`SqlxRepository::transaction`](super::SqlxRepository::transaction). In M1
/// this only supports SQLite.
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
        query: Query,
    ) -> Result<Paginated<Vec<T>>, DbError> {
        self.repository::<T>().find_all(query).await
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

    /// Return the total number of records matching the given query inside this
    /// transaction.
    pub async fn count_with_query<T: SqlxModel>(&mut self, query: &Query) -> Result<i64, DbError> {
        self.repository::<T>().count_with_query(query).await
    }
}

/// A repository that executes queries against a single SQLx transaction.
///
/// Returned by [`SqlxRepository::transaction`](super::SqlxRepository::transaction)
/// and [`SqlxTransaction::repository`]. In M1 this type is only available for
/// SQLite and only supports the same model as the parent repository.
pub struct SqlxTxRepository<'tx, T: SqlxModel> {
    tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>,
    _phantom: PhantomData<T>,
}

impl<'tx, T: SqlxModel> SqlxTxRepository<'tx, T> {
    /// Create a new transaction repository from an active SQLx transaction.
    pub(crate) fn new(tx: &'tx mut sqlx::Transaction<'static, sqlx::Sqlite>) -> Self {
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
    pub async fn find_all(&mut self, query: Query) -> Result<Paginated<Vec<T>>, DbError> {
        let total = self.count_with_query(&query).await?;
        let (sql, args) = build_select_sql::<T>(&query);

        let items = sqlx::query_as_with::<_, T, _>(&sql, args)
            .fetch_all(&mut **self.tx)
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

    /// Insert a new record, updating the model's generated primary key.
    pub async fn insert(&mut self, model: &mut T) -> Result<(), DbError> {
        let sql = insert_sql::<T>();
        let query = sqlx::query(&sql);
        let query = model.bind_for_insert(query);
        query.execute(&mut **self.tx).await?;

        // The transaction holds one connection, so `last_insert_rowid()` reads
        // the id generated by the insert just executed on it.
        let id = sqlx::query_scalar::<_, T::Id>("SELECT last_insert_rowid()")
            .fetch_one(&mut **self.tx)
            .await?;
        model.set_generated_id(id);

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

    /// Return the total number of records matching the given query.
    pub async fn count_with_query(&mut self, query: &Query) -> Result<i64, DbError> {
        let (sql, args) = count_sql_with_query::<T>(query);
        let (count,) = sqlx::query_as_with::<_, (i64,), _>(&sql, args)
            .fetch_one(&mut **self.tx)
            .await?;

        Ok(count)
    }
}
