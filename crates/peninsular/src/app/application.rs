//! Application builder and HTTP server lifecycle.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::routing::MethodRouter;
use tower_cookies::CookieManagerLayer;
use tower_http::trace::TraceLayer;

use crate::Error;
use crate::auth::MemoryRateLimiter;
use crate::config::{Config, Environment};
use crate::controller::Controller;
use crate::db::Database;
use crate::i18n::I18n;
use crate::view::View;

/// The main Peninsular application builder.
pub struct Application {
    state: super::AppState,
    router: Router<super::AppState>,
}

impl Application {
    /// Create a new application from configuration.
    ///
    /// Connects to the database, runs migrations if `auto_migrate` is enabled,
    /// and loads the view engine from `config.views_root`.
    pub async fn new(config: Config) -> Result<Self, Error> {
        let view = View::load(&config.views_root)?;
        Self::new_with_view(config, view).await
    }

    /// Create a new application from configuration and a pre-built view engine.
    ///
    /// This is the entry point used by generated apps that load views through
    /// the `embed_views!` macro, which embeds view sources in release builds.
    pub async fn new_with_view(config: Config, view: View) -> Result<Self, Error> {
        let view = view.with_environment(config.env);
        let live_reload = config.env == Environment::Development;
        let db = Database::connect(&config.database_url).await?;
        let jobs_db = Database::connect(&config.jobs_database_url).await?;

        if config.auto_migrate {
            db.run_migrations(&config.project_root).await?;
        }

        let i18n = I18n::load_with_locale(&config.project_root, &config.default_locale)
            .unwrap_or_else(|err| {
                tracing::warn!("failed to load locale catalogs: {err}");
                I18n::empty(&config.default_locale)
            });

        let state = super::AppState {
            config: std::sync::Arc::new(config),
            db,
            jobs_db,
            view,
            i18n: std::sync::Arc::new(i18n),
            rate_limiter: Arc::new(MemoryRateLimiter::new()),
        };

        tracing::info!(
            "application {} loaded for {}",
            state.config.name,
            state.config.env.name()
        );

        // Assets are the fallback so application routes always take precedence.
        let mut router = Router::new().fallback(super::assets::serve);

        if live_reload {
            router = router.route(
                super::dev_reload::EVENTS_PATH,
                axum::routing::get(super::dev_reload::events),
            );
        }

        Ok(Self { state, router })
    }

    /// Return a clone of the shared state.
    pub fn state(&self) -> super::AppState {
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
            .layer(axum::middleware::from_fn(
                super::method_override::method_override_layer,
            ))
            .with_state(self.state.clone())
    }

    /// Mount a plain Axum route.
    pub fn route(mut self, path: &str, method_router: MethodRouter<super::AppState>) -> Self {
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
        let router = self.router();

        axum::serve(listener, router).await
    }
}
