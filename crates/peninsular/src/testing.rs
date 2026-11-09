//! Integration-test helpers for Peninsular applications.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::response::Response;
use tower::ServiceExt;

use crate::Error;
use crate::app::Application;
use crate::config::Config;
use crate::controller::Controller;

/// An isolated Peninsular application for integration tests.
///
/// `TestApp` loads configuration from a project root, overrides the database
/// URL to a test-scoped SQLite file, and exposes convenience methods for
/// issuing requests against the mounted router.
pub struct TestApp {
    project_root: PathBuf,
    application: Application,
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

        Ok(Self {
            project_root,
            application,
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

    /// Send a request to the application and return its response.
    pub async fn request(&self, request: Request<Body>) -> Result<Response, Error> {
        let response = self
            .router()
            .oneshot(request)
            .await
            .map_err(|err| Error::Internal(format!("request failed: {err}")))?;

        Ok(response)
    }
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
        let request = Request::builder()
            .uri("/things")
            .body(Body::empty())
            .unwrap();
        let response = app.request(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
