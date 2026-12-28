//! Per-request controller context.

use std::sync::Arc;

use axum::http::Method;

use crate::config::Config;
use crate::db::{Database, DbError};
use crate::i18n::I18n;
use crate::jobs::Job;
use crate::repository::{SqlxModel, SqlxRepository, SqlxTransaction};
use crate::session::Session;
use crate::view::{RequestView, View};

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
    jobs_db: Database,
    i18n: Arc<I18n>,
}

impl ControllerContext {
    /// Build a context from shared state and the current request session.
    pub fn new(state: super::AppState, session: Session) -> Self {
        Self {
            config: state.config,
            view: state.view,
            session,
            db: state.db,
            jobs_db: state.jobs_db,
            i18n: state.i18n,
        }
    }

    /// Return a reference to the application configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Return a view bound to the current request's session context.
    ///
    /// Request-scoped template helpers such as `csrf_token()` read the token
    /// from this context while rendering.
    pub fn view(&self) -> RequestView<'_> {
        RequestView::new(&self.view, Some(self.csrf_token()))
    }

    /// Return a reference to the current session.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Return a reference to the loaded locale catalogs.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// Return the CSRF token for the current session, generating one if needed.
    ///
    /// Render this value into forms as a hidden `csrf_token` field.
    pub fn csrf_token(&self) -> String {
        crate::csrf::Csrf::new().token(&self.session)
    }

    /// Verify a submitted CSRF token against the current session.
    ///
    /// Returns [`Error::Forbidden`](crate::Error::Forbidden) if the token is
    /// missing, invalid, or submitted with a safe HTTP method.
    pub fn verify_csrf(&self, supplied: &str, method: &Method) -> Result<(), crate::Error> {
        if crate::csrf::Csrf::new().verify(&self.session, supplied, method) {
            Ok(())
        } else {
            Err(crate::Error::Forbidden)
        }
    }

    /// Return a repository for the given model type backed by the shared
    /// database handle.
    pub fn repository<T: SqlxModel>(&self) -> SqlxRepository<'_, T> {
        SqlxRepository::new(&self.db)
    }

    /// Enqueue a background job on its default queue using the dedicated jobs
    /// database.
    pub async fn enqueue<J: Job>(&self, job: J) -> Result<i64, crate::Error> {
        crate::jobs::enqueue(&self.jobs_db, job)
            .await
            .map_err(|err| crate::Error::Job(err.to_string()))
    }

    /// Enqueue a background job onto a specific queue using the dedicated jobs
    /// database.
    pub async fn enqueue_on<J: Job>(&self, queue_name: &str, job: J) -> Result<i64, crate::Error> {
        crate::jobs::enqueue_on(&self.jobs_db, queue_name, job)
            .await
            .map_err(|err| crate::Error::Job(err.to_string()))
    }

    /// Return a clone of the underlying application database handle.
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
        let Database::Sqlite(pool) = &self.db;

        let mut tx = pool.begin().await?;
        let mut ctx = SqlxTransaction::new(&mut tx);

        match f(&mut ctx).await {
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
