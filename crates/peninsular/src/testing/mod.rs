//! Integration-test helpers for Peninsular applications.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::response::Response;
use axum::routing::MethodRouter;
use serde::Serialize;
use tower::ServiceExt;

use crate::Error;
use crate::app::Application;
use crate::config::Config;
use crate::controller::Controller;
use crate::db::{Database, DbError};
use crate::repository::{SqlxModel, SqlxRepository};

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
}

impl TestApp {
    /// Create a test app in the given project directory.
    ///
    /// The directory is expected to contain a `Peninsular.toml` and an
    /// `app/views` directory. The database URL is replaced with a SQLite file
    /// under the project root so tests do not touch the configured database.
    pub async fn new_in(root: impl AsRef<Path>) -> Result<Self, Error> {
        let project_root = root.as_ref().to_path_buf();

        std::fs::create_dir_all(project_root.join("app/views"))
            .map_err(|err| Error::Internal(format!("failed to create views directory: {err}")))?;

        let mut config = Config::load_from(&project_root)?;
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
    pub async fn seed<F, Fut, T>(&self, f: F) -> Result<(), DbError>
    where
        F: FnOnce(&mut SqlxRepository<'_, T>) -> Fut,
        Fut: std::future::Future<Output = Result<(), DbError>>,
        T: SqlxModel,
    {
        let mut repo = SqlxRepository::<T>::new(&self.db);
        f(&mut repo).await
    }

    /// Send a `GET` request and return a typed test response.
    pub async fn get(&self, path: &str) -> Result<TestResponse, Error> {
        let request = Request::builder()
            .uri(path)
            .body(Body::empty())
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        Ok(TestResponse::new(response).await)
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
        Ok(TestResponse::new(response).await)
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
        Ok(TestResponse::new(response).await)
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
        Ok(TestResponse::new(response).await)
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
        Ok(TestResponse::new(response).await)
    }

    /// Send a `DELETE` request.
    pub async fn delete(&self, path: &str) -> Result<TestResponse, Error> {
        let request = Request::builder()
            .uri(path)
            .method("DELETE")
            .body(Body::empty())
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        Ok(TestResponse::new(response).await)
    }

    /// Send a raw request to the application and return its response.
    pub async fn request(&self, request: Request<Body>) -> Result<Response, Error> {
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
        let test_response = TestResponse::new(response).await;

        assert_eq!(test_response.text(), "hello");
    }
}
