//! Per-request controller context.

use std::sync::Arc;

use crate::config::Config;
use crate::db::{Database, DbError};
use crate::repository::{SqlxModel, SqlxRepository, SqlxTransaction};
use crate::session::Session;
use crate::view::View;

/// Per-request context passed to controller actions.
///
/// `ControllerContext` exposes configuration, the view engine, the session,
/// and a repository factory. It intentionally does not expose the raw
/// [`Database`] handle; controllers talk to persistence through
/// [`Repository`](crate::repository::Repository).
#[derive(Clone)]
pub struct ControllerContext {
    config: Arc<Config>,
    view: View,
    session: Session,
    db: Database,
}

impl ControllerContext {
    /// Build a context from shared state and the current request session.
    pub fn new(state: super::AppState, session: Session) -> Self {
        Self {
            config: state.config,
            view: state.view,
            session,
            db: state.db,
        }
    }

    /// Return a reference to the application configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Return a reference to the view engine.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// Return a reference to the current session.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Return a repository for the given model type backed by the shared
    /// database handle.
    pub fn repository<T: SqlxModel>(&self) -> SqlxRepository<'_, T> {
        SqlxRepository::new(&self.db)
    }

    /// Return a clone of the underlying database handle.
    #[cfg(test)]
    pub(crate) fn db(&self) -> Database {
        self.db.clone()
    }

    /// Run a multi-model transaction.
    ///
    /// The async closure receives a [`SqlxTransaction`] context that can create
    /// repositories for any model. If the closure returns `Err`, the
    /// transaction is rolled back automatically; otherwise it is committed.
    ///
    /// ```ignore
    /// ctx.transaction(async |tx| {
    ///     let mut order_repo = tx.repository::<Order>();
    ///     let mut inventory_repo = tx.repository::<Inventory>();
    ///
    ///     order_repo.insert(&mut order).await?;
    ///     inventory_repo.decrement(item_id, qty).await?;
    ///
    ///     Ok(order)
    /// }).await?;
    /// ```
    pub async fn transaction<F, T>(&self, f: F) -> Result<T, DbError>
    where
        F: for<'tx> AsyncFnOnce(&'tx mut SqlxTransaction<'tx>) -> Result<T, DbError>,
    {
        let Database::Sqlite(pool) = &self.db else {
            return Err(DbError::UnsupportedOperation);
        };

        let mut tx = pool.begin().await?;
        let mut ctx = SqlxTransaction::new(&mut tx);

        match f(&mut ctx).await {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(err) => {
                tx.rollback().await?;
                Err(err)
            }
        }
    }
}
