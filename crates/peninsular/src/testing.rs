//! Integration-test helpers for Peninsular applications.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::Response;
use serde::Serialize;
use tower::ServiceExt;

use crate::Error;
use crate::app::Application;
use crate::config::Config;
use crate::controller::Controller;
use crate::db::{Database, DbError};
use crate::repository::{SqlxModel, SqlxRepository};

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

    /// Return a clone of the Axum router with state applied.
    pub fn router(&self) -> Router<()> {
        self.application.router()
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
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .map_err(|err| Error::Internal(format!("failed to build request: {err}")))?;

        let response = self.request(request).await?;
        Ok(TestResponse::new(response).await)
    }

    /// Send a `POST` request with a URL-encoded form body.
    pub async fn post_form(
        &self,
        path: &str,
        body: impl Serialize,
    ) -> Result<TestResponse, Error> {
        let body = serde_urlencoded::to_string(&body)
            .map_err(|err| Error::Internal(format!("failed to serialize form: {err}")))?;

        let request = Request::builder()
            .uri(path)
            .method("POST")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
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
            .header(header::CONTENT_TYPE, "application/json")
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

/// A response wrapper for integration-test assertions.
pub struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl TestResponse {
    async fn new(response: Response) -> Self {
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap_or_default();

        Self {
            status,
            headers,
            body,
        }
    }

    /// Return the HTTP status code.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// Return the response headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// Return the raw response body bytes.
    pub fn body(&self) -> &Bytes {
        &self.body
    }

    /// Return the response body as a UTF-8 string.
    ///
    /// Returns an empty string if the body is not valid UTF-8.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Deserialize the JSON response body.
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }

    /// Assert that the response status is `200 OK`.
    pub fn assert_ok(&self) -> &Self {
        assert_eq!(
            self.status,
            StatusCode::OK,
            "expected 200 OK, got {} with body: {}",
            self.status,
            self.text()
        );
        self
    }

    /// Assert that the response status is `201 Created`.
    pub fn assert_created(&self) -> &Self {
        assert_eq!(
            self.status,
            StatusCode::CREATED,
            "expected 201 Created, got {} with body: {}",
            self.status,
            self.text()
        );
        self
    }

    /// Assert that the response status is `404 Not Found`.
    pub fn assert_not_found(&self) -> &Self {
        assert_eq!(
            self.status,
            StatusCode::NOT_FOUND,
            "expected 404 Not Found, got {} with body: {}",
            self.status,
            self.text()
        );
        self
    }

    /// Assert that the response redirects to the given location.
    pub fn assert_redirect(&self, location: &str) -> &Self {
        assert!(
            self.status.is_redirection(),
            "expected redirect, got {} with body: {}",
            self.status,
            self.text()
        );

        let actual = self
            .headers
            .get(header::LOCATION)
            .map(|value| value.to_str().unwrap_or(""))
            .unwrap_or("");

        assert_eq!(
            actual, location,
            "expected redirect to {location}, got {actual}"
        );
        self
    }

    /// Assert that the response body contains the given substring.
    pub fn assert_contains(&self, needle: &str) -> &Self {
        let text = self.text();
        assert!(
            text.contains(needle),
            "expected body to contain {needle:?}, got: {text}"
        );
        self
    }

    /// Assert that the response body does not contain the given substring.
    pub fn assert_does_not_contain(&self, needle: &str) -> &Self {
        let text = self.text();
        assert!(
            !text.contains(needle),
            "expected body not to contain {needle:?}, got: {text}"
        );
        self
    }

    /// Assert that a header equals the expected value.
    pub fn assert_header(&self, name: &str, value: &str) -> &Self {
        let actual = self
            .headers
            .get(name)
            .map(|value| value.to_str().unwrap_or(""))
            .unwrap_or("");
        assert_eq!(actual, value, "expected header {name} = {value:?}, got {actual:?}");
        self
    }
}

/// Connect to a temporary SQLite database for unit tests that do not need a
/// full `TestApp`.
pub async fn test_database() -> Result<Database, DbError> {
    let url = format!("sqlite:file:test_{}?mode=memory&cache=shared", uuid::Uuid::new_v4());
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
        let response = Response::builder()
            .body(Body::from("hello"))
            .unwrap();
        let test_response = TestResponse::new(response).await;

        assert_eq!(test_response.text(), "hello");
    }
}
