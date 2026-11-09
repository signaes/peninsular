//! Application builder and shared state.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::routing::MethodRouter;
use tower_cookies::CookieManagerLayer;
use tower_http::trace::TraceLayer;

use crate::Error;
use crate::config::Config;
use crate::controller::Controller;
use crate::db::{Database, DbError};
use crate::repository::{SqlxModel, SqlxRepository, SqlxTransaction};
use crate::session::Session;
use crate::view::View;

/// Shared application state passed to every handler.
#[derive(Clone)]
pub struct AppState {
    /// Application configuration.
    pub config: Arc<Config>,

    /// Database handle.
    pub db: Database,

    /// View engine.
    pub view: View,
}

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
    pub fn new(state: AppState, session: Session) -> Self {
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

/// The main Peninsular application builder.
pub struct Application {
    state: AppState,
    router: Router<AppState>,
}

impl Application {
    /// Create a new application from configuration.
    ///
    /// Connects to the database, runs migrations if `auto_migrate` is enabled,
    /// and loads the view engine.
    pub async fn new(config: Config) -> Result<Self, Error> {
        let db = Database::connect(&config.database_url).await?;

        if config.auto_migrate {
            db.run_migrations(&config.project_root).await?;
        }

        let view = View::load(&config.views_root)?;
        let state = AppState {
            config: Arc::new(config),
            db,
            view,
        };

        tracing::info!(
            "application {} loaded for {}",
            state.config.name,
            state.config.env.name()
        );

        let router = Router::new();

        Ok(Self { state, router })
    }

    /// Return a clone of the shared state.
    pub fn state(&self) -> AppState {
        self.state.clone()
    }

    /// Return a clone of the Axum router with state applied.
    ///
    /// Useful for integration tests that use `tower::ServiceExt::oneshot`.
    pub fn router(&self) -> Router<()> {
        self.router
            .clone()
            .layer(axum::middleware::from_fn_with_state(
                self.state.clone(),
                crate::session::session_layer,
            ))
            .layer(CookieManagerLayer::default())
            .layer(TraceLayer::new_for_http())
            .with_state(self.state.clone())
    }

    /// Mount a plain Axum route.
    pub fn route(mut self, path: &str, method_router: MethodRouter<AppState>) -> Self {
        self.router = self.router.route(path, method_router);
        self
    }

    /// Mount RESTful routes for a controller.
    pub fn resource<C: Controller>(mut self) -> Self {
        self.router = C::routes(self.router);
        self
    }

    /// Start the HTTP server and block until shutdown.
    pub async fn run(self) -> std::io::Result<()> {
        let bind: SocketAddr = self
            .state
            .config
            .bind
            .parse()
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidInput, err))?;

        let listener = tokio::net::TcpListener::bind(bind).await?;
        let router = self
            .router
            .layer(axum::middleware::from_fn_with_state(
                self.state.clone(),
                crate::session::session_layer,
            ))
            .layer(CookieManagerLayer::default())
            .layer(TraceLayer::new_for_http())
            .with_state(self.state);

        axum::serve(listener, router).await
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use serial_test::serial;
    use tower::ServiceExt;

    use super::*;
    use crate::controller::Controller;
    use crate::repository::{Repository, SqlxRepository};

    #[derive(Clone)]
    struct ThingsController;

    impl Controller for ThingsController {
        fn base_path() -> &'static str {
            "/things"
        }
    }

    #[tokio::test]
    async fn boots_and_serves_controller_routes() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("app/views")).unwrap();

        let mut config = Config::load_from(root.path()).unwrap();
        config.database_url = format!("sqlite:{}", root.path().join("test.db").display());

        let app = Application::new(config)
            .await
            .unwrap()
            .resource::<ThingsController>();
        let router = app.router();
        let request = Request::builder()
            .uri("/things")
            .body(Body::empty())
            .unwrap();

        let response = router.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "users"]
    struct TxUser {
        #[primary_key]
        id: i64,
        name: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "profiles"]
    struct TxProfile {
        #[primary_key]
        id: i64,
        user_id: i64,
        bio: String,
    }

    async fn context_with_db(dir: &tempfile::TempDir) -> ControllerContext {
        let mut config = Config::load_from(dir.path()).unwrap();
        config.database_url = format!("sqlite:{}", dir.path().join("test.db").display());

        let app = Application::new(config).await.unwrap();
        ControllerContext::new(app.state(), Session::default())
    }

    async fn create_tables(db: &Database) {
        let Database::Sqlite(pool) = db else {
            panic!("expected sqlite database");
        };

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL);
             CREATE TABLE profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, bio TEXT NOT NULL);",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    #[serial]
    async fn transaction_commits_both_models_on_ok() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        let db = ctx.db.clone();
        create_tables(&db).await;

        let user_id: i64 = ctx
            .transaction(async |tx| {
                let mut user = TxUser {
                    id: 0,
                    name: "Ada".to_string(),
                };
                tx.insert(&mut user).await?;

                let mut profile = TxProfile {
                    id: 0,
                    user_id: user.id,
                    bio: "Hello".to_string(),
                };
                tx.insert(&mut profile).await?;

                Ok(user.id)
            })
            .await
            .unwrap();

        assert_eq!(user_id, 1);

        let mut users = SqlxRepository::<TxUser>::new(&db);
        let mut profiles = SqlxRepository::<TxProfile>::new(&db);
        assert_eq!(users.count().await.unwrap(), 1);
        assert_eq!(profiles.count().await.unwrap(), 1);
    }

    #[tokio::test]
    #[serial]
    async fn transaction_rolls_back_both_models_on_err() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        let db = ctx.db.clone();
        create_tables(&db).await;

        let result: Result<(), DbError> = ctx
            .transaction(async |tx| {
                let mut user = TxUser {
                    id: 0,
                    name: "Ada".to_string(),
                };
                tx.insert(&mut user).await?;

                let mut profile = TxProfile {
                    id: 0,
                    user_id: user.id,
                    bio: "Hello".to_string(),
                };
                tx.insert(&mut profile).await?;

                Err(DbError::UnsupportedOperation)
            })
            .await;

        assert!(result.is_err());

        let mut users = SqlxRepository::<TxUser>::new(&db);
        let mut profiles = SqlxRepository::<TxProfile>::new(&db);
        assert_eq!(users.count().await.unwrap(), 0);
        assert_eq!(profiles.count().await.unwrap(), 0);
    }
}
