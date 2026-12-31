//! Integration-test helpers for Peninsular applications.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderValue, Request, header};
use axum::response::Response;
use axum::routing::MethodRouter;
use serde::Serialize;
use tower::ServiceExt;

use crate::Error;
use crate::app::Application;
use crate::config::{Config, Environment};
use crate::controller::Controller;
use crate::csrf::Csrf;
use crate::db::{Database, DbError};
use crate::repository::{SqlxModel, SqlxRepository};
use crate::session::{SESSION_COOKIE, Session};

mod response;

pub use response::TestResponse;

/// An isolated Peninsular application for integration tests.
///
/// `TestApp` loads configuration from a project root, overrides the database
/// URL to a test-scoped SQLite file, and exposes convenience methods for
/// issuing requests against the mounted router.
pub struct TestApp {
    project_root: PathBuf,
    application: Application,
    db: Database,
    cookie: Option<String>,
}

impl TestApp {
    /// Create a test app in the given project directory.
    ///
    /// The directory is expected to contain a `Peninsular.toml` and an
    /// `app/views` directory. The database URL is replaced with a SQLite file
    /// under the project root so tests do not touch the configured database.
    pub async fn new_in(root: impl AsRef<Path>) -> Result<Self, Error> {
        Self::build(root, None).await
    }

    /// Create a test app in an explicit environment.
    ///
    /// Overrides the environment loaded from configuration or `PENINSULAR_ENV`,
    /// so tests can request either development or production behaviour without
    /// touching process environment variables.
    pub async fn new_in_with_env(root: impl AsRef<Path>, env: Environment) -> Result<Self, Error> {
        Self::build(root, Some(env)).await
    }

    async fn build(root: impl AsRef<Path>, env: Option<Environment>) -> Result<Self, Error> {
        let project_root = root.as_ref().to_path_buf();

        std::fs::create_dir_all(project_root.join("app/views"))
            .map_err(|err| Error::Internal(format!("failed to create views directory: {err}")))?;

        let mut config = Config::load_from(&project_root)?;

        if let Some(env) = env {
            config.env = env;
        }

        let database_id = uuid::Uuid::new_v4();
        config.database_url =
            format!("sqlite:file:peninsular_test_{database_id}?mode=memory&cache=shared");
        config.jobs_database_url =
            format!("sqlite:file:peninsular_test_jobs_{database_id}?mode=memory&cache=shared");

        let application = Application::new(config).await?;
        let db = application.state().db;

        Ok(Self {
            project_root,
            application,
            db,
            cookie: None,
        })
    }

    /// Return the project root used by the app.
    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    /// Mount a controller.
    pub fn resource<C: Controller>(mut self) -> Self {
        self.application = self.application.resource::<C>();
        self
    }

    /// Mount a plain Axum route.
    pub fn route(mut self, path: &str, method_router: MethodRouter<crate::app::AppState>) -> Self {
        self.application = self.application.route(path, method_router);
        self
    }

    /// Set a session cookie to send with subsequent requests.
    ///
    /// Use this together with [`Self::csrf_token`] to preserve a session and
    /// its CSRF token across multiple requests in a test.
    pub fn with_cookie(mut self, cookie: impl Into<String>) -> Self {
        self.cookie = Some(cookie.into());
        self
    }

    /// Create a session with a fresh CSRF token and return the token plus a
    /// `Cookie` header value that can be passed to [`Self::with_cookie`].
    pub fn csrf_token(&self) -> (String, String) {
        let session = Session::default();
        let token = Csrf::new().token(&session);
        let secret = &self.application.state().config.secret_key;
        let signed = session.sign(secret).expect("failed to sign session");
        let cookie = format!("{SESSION_COOKIE}={signed}");
        (token, cookie)
    }

    /// Return a clone of the Axum router with state applied.
    pub fn router(&self) -> Router<()> {
        self.application.router()
    }

    /// Return a reference to the test database handle.
    pub fn db(&self) -> &Database {
        &self.db
    }

    /// Return a repository for the given model backed by the test database.
    pub fn repository<T: SqlxModel>(&self) -> SqlxRepository<'_, T> {
        SqlxRepository::new(&self.db)
    }

    /// Run a seed function against the test database.
    ///
    /// Use this to load fixtures before a test:
    ///
    /// ```ignore
    /// app.seed(|repo| Box::pin(async move {
    ///     let mut post = Post { id: 0, title: "Hello".into(), body: "World".into() };
    ///     repo.insert(&mut post).await
    /// })).await.unwrap();
    /// ```
    pub async fn seed<'db, F, T>(&'db self, f: F) -> Result<(), DbError>
    where
        T: SqlxModel,
        F: for<'a> FnOnce(
            &'a mut SqlxRepository<'db, T>,
        ) -> crate::repository::BoxFuture<'a, Result<(), DbError>>,
    {
        let mut repo = SqlxRepository::<T>::new(&self.db);
        f(&mut repo).await
    }

    /// Run an application-owned seed hook against the test database.
    ///
    /// This is the same `seeds::run` hook that `peninsular seed` runs through
    /// `src/bin/seed.rs`, so tests exercise the application's real seed path:
    ///
    /// ```ignore
    /// app.run_seed(|db| Box::pin(my_app::seeds::run(db))).await.unwrap();
    /// ```
    pub async fn run_seed<'db, F, R, E>(&'db self, seed: F) -> Result<R, E>
    where
        F: FnOnce(&'db Database) -> crate::repository::BoxFuture<'db, Result<R, E>>,
    {
        seed(&self.db).await
    }

    /// Send a `GET` request and return a typed test response.
    pub async fn get(&self, path: &str) -> Result<TestResponse, Error> {
        let request = Request::builder()
            .uri(path)
            .body(Body::empty())
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a `POST` request with a JSON body.
    pub async fn post(&self, path: &str, body: impl Serialize) -> Result<TestResponse, Error> {
        let body = serde_json::to_vec(&body)
            .map_err(|err| Error::Internal(format!("failed to serialize body: {err}")))?;

        let request = Request::builder()
            .uri(path)
            .method("POST")
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a `POST` request with a URL-encoded form body.
    pub async fn post_form(&self, path: &str, body: impl Serialize) -> Result<TestResponse, Error> {
        let body = serde_urlencoded::to_string(&body)
            .map_err(|err| Error::Internal(format!("failed to serialize form: {err}")))?;

        let request = Request::builder()
            .uri(path)
            .method("POST")
            .header(
                axum::http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(Body::from(body))
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a `PUT` request with a JSON body.
    pub async fn put(&self, path: &str, body: impl Serialize) -> Result<TestResponse, Error> {
        let body = serde_json::to_vec(&body)
            .map_err(|err| Error::Internal(format!("failed to serialize body: {err}")))?;

        let request = Request::builder()
            .uri(path)
            .method("PUT")
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a `PUT` request with a URL-encoded form body.
    pub async fn put_form(&self, path: &str, body: impl Serialize) -> Result<TestResponse, Error> {
        let body = serde_urlencoded::to_string(&body)
            .map_err(|err| Error::Internal(format!("failed to serialize form: {err}")))?;

        let request = Request::builder()
            .uri(path)
            .method("PUT")
            .header(
                axum::http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(Body::from(body))
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a `DELETE` request.
    pub async fn delete(&self, path: &str) -> Result<TestResponse, Error> {
        let request = Request::builder()
            .uri(path)
            .method("DELETE")
            .body(Body::empty())
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        TestResponse::new(response).await
    }

    /// Send a raw request to the application and return its response.
    pub async fn request(&self, mut request: Request<Body>) -> Result<Response, Error> {
        if let Some(cookie) = &self.cookie {
            request.headers_mut().insert(
                header::COOKIE,
                HeaderValue::from_str(cookie)
                    .map_err(|err| Error::Internal(format!("invalid cookie: {err}")))?,
            );
        }

        let response = self
            .router()
            .oneshot(request)
            .await
            .map_err(|err| Error::Internal(format!("request failed: {err}")))?;

        Ok(response)
    }
}

/// Connect to a temporary SQLite database for unit tests that do not need a
/// full `TestApp`.
pub async fn test_database() -> Result<Database, DbError> {
    let url = format!(
        "sqlite:file:test_{}?mode=memory&cache=shared",
        uuid::Uuid::new_v4()
    );
    Database::connect(&url).await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};

    use super::*;
    use crate::controller::Controller;
    use crate::repository::Repository;

    #[derive(Clone)]
    struct ThingsController;

    impl Controller for ThingsController {
        fn base_path() -> &'static str {
            "/things"
        }
    }

    #[tokio::test]
    async fn test_app_boots_and_routes_requests() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("app/views")).unwrap();

        let app = TestApp::new_in(root.path())
            .await
            .unwrap()
            .resource::<ThingsController>();
        let response = app.get("/things").await.unwrap();

        response.assert_not_found();
    }

    #[tokio::test]
    async fn test_app_builds_raw_requests() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("app/views")).unwrap();

        let app = TestApp::new_in(root.path()).await.unwrap();
        let request = Request::builder()
            .uri("/missing")
            .body(Body::empty())
            .unwrap();

        let response = app.request(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn test_response_text_decodes_body() {
        let response = Response::builder().body(Body::from("hello")).unwrap();
        let test_response = TestResponse::new(response).await.unwrap();

        assert_eq!(test_response.text(), "hello");
    }

    async fn echo() -> &'static str {
        "ok"
    }

    async fn cookie_echo(headers: axum::http::HeaderMap) -> String {
        headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string()
    }

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "things"]
    struct Thing {
        #[primary_key]
        id: i64,
        name: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
    #[sqlx(transparent)]
    struct InvoiceId(i64);

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "invoices"]
    struct Invoice {
        #[primary_key]
        id: InvoiceId,
        title: String,
    }

    struct FailingSerialize;

    impl serde::Serialize for FailingSerialize {
        fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            use serde::ser::Error as _;

            Err(S::Error::custom("nope"))
        }
    }

    #[tokio::test]
    async fn test_app_reports_invalid_requests_and_serialization_errors() {
        let root = tempfile::tempdir().unwrap();
        let app = TestApp::new_in(root.path()).await.unwrap();
        let bad_path = "/bad path";

        assert!(app.get(bad_path).await.is_err());
        assert!(app.post(bad_path, serde_json::json!({})).await.is_err());
        assert!(
            app.post_form(bad_path, serde_json::json!({}))
                .await
                .is_err()
        );
        assert!(app.put(bad_path, serde_json::json!({})).await.is_err());
        assert!(app.put_form(bad_path, serde_json::json!({})).await.is_err());
        assert!(app.post("/x", FailingSerialize).await.is_err());
        assert!(app.post_form("/x", FailingSerialize).await.is_err());
        assert!(app.put("/x", FailingSerialize).await.is_err());
        assert!(app.put_form("/x", FailingSerialize).await.is_err());
        assert!(app.with_cookie("bad\ncookie").get("/").await.is_err());

        let file_root = tempfile::tempdir().unwrap();
        let file = file_root.path().join("not_a_dir");
        std::fs::write(&file, "x").unwrap();
        assert!(TestApp::new_in(&file).await.is_err());
    }

    #[tokio::test]
    async fn test_app_runs_application_seed_hook() {
        let root = tempfile::tempdir().unwrap();
        let app = TestApp::new_in(root.path()).await.unwrap();

        let report = app
            .run_seed(|db| {
                Box::pin(async move {
                    let Database::Sqlite(pool) = db;
                    sqlx::query("CREATE TABLE seed_items (id INTEGER PRIMARY KEY)")
                        .execute(pool)
                        .await
                        .unwrap();
                    Ok::<usize, DbError>(1)
                })
            })
            .await
            .unwrap();

        assert_eq!(report, 1);
    }

    #[tokio::test]
    async fn test_app_helpers_cover_http_methods_cookies_and_seed() {
        let root = tempfile::tempdir().unwrap();
        let app = TestApp::new_in(root.path())
            .await
            .unwrap()
            .route("/echo", axum::routing::post(echo).put(echo).delete(echo))
            .route("/cookie", axum::routing::get(cookie_echo));

        assert_eq!(app.project_root(), root.path());
        let (token, cookie) = app.csrf_token();
        assert!(!token.is_empty());
        assert!(cookie.starts_with("peninsular_session="));

        let body = serde_json::json!({"name": "Ada"});
        app.post("/echo", &body).await.unwrap().assert_ok();
        app.post_form("/echo", &body).await.unwrap().assert_ok();
        app.put("/echo", &body).await.unwrap().assert_ok();
        app.put_form("/echo", &body).await.unwrap().assert_ok();
        app.delete("/echo").await.unwrap().assert_ok();

        let crate::db::Database::Sqlite(pool) = app.db();
        sqlx::query(
            "CREATE TABLE things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        )
        .execute(pool)
        .await
        .unwrap();

        app.seed(|repo| {
            Box::pin(async move {
                let mut thing = Thing {
                    id: 0,
                    name: "Ada".to_string(),
                };
                repo.insert(&mut thing).await
            })
        })
        .await
        .unwrap();

        let mut repo = app.repository::<Thing>();
        assert_eq!(repo.count().await.unwrap(), 1);

        app.with_cookie("a=b")
            .get("/cookie")
            .await
            .unwrap()
            .assert_contains("a=b");
    }

    #[tokio::test]
    async fn test_app_repository_round_trip_with_typed_id() {
        let root = tempfile::tempdir().unwrap();
        let app = TestApp::new_in(root.path()).await.unwrap();

        let crate::db::Database::Sqlite(pool) = app.db();
        sqlx::query(
            "CREATE TABLE invoices (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        )
        .execute(pool)
        .await
        .unwrap();

        app.seed(|repo| {
            Box::pin(async move {
                let mut invoice = Invoice {
                    id: InvoiceId(0),
                    title: "First".to_string(),
                };
                repo.insert(&mut invoice).await?;
                assert_eq!(invoice.id, InvoiceId(1));
                Ok(())
            })
        })
        .await
        .unwrap();

        let mut repo = app.repository::<Invoice>();
        let mut second = Invoice {
            id: InvoiceId(0),
            title: "Second".to_string(),
        };
        repo.insert(&mut second).await.unwrap();
        assert_eq!(second.id, InvoiceId(2));

        let found = repo.find_by_id(InvoiceId(1)).await.unwrap().unwrap();
        assert_eq!(found.title, "First");
        assert_eq!(repo.count().await.unwrap(), 2);

        repo.delete(&found).await.unwrap();
        assert_eq!(repo.count().await.unwrap(), 1);
    }
}
