//! Central error type and HTTP error responses.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// The central error type for Peninsular applications.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Configuration error.
    #[error("config error: {0}")]
    Config(#[from] crate::config::ConfigError),

    /// Database error.
    #[error("database error: {0}")]
    Database(#[from] crate::db::DbError),

    /// Model error.
    #[error("model error: {0}")]
    Model(#[from] crate::model::ModelError),

    /// View rendering error.
    #[error("view error: {0}")]
    View(String),

    /// A requested resource was not found.
    #[error("not found")]
    NotFound,

    /// Validation error, typically from a form.
    #[error("validation error: {0}")]
    Validation(String),

    /// Authentication error.
    #[error("unauthorized")]
    Unauthorized,

    /// Forbidden action.
    #[error("forbidden")]
    Forbidden,

    /// A generic internal error.
    #[error("internal error: {0}")]
    Internal(String),

    /// A background job error.
    #[error("job error: {0}")]
    Job(String),
}

impl From<crate::auth::RateLimitError> for Error {
    fn from(err: crate::auth::RateLimitError) -> Self {
        Self::Internal(err.to_string())
    }
}

impl Error {
    /// Return the HTTP status code that best represents this error.
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Return a short, safe message for external error pages.
    pub fn public_message(&self) -> String {
        match self {
            Self::NotFound => "The requested page was not found.".to_string(),
            Self::Validation(_) => "Please check your input and try again.".to_string(),
            Self::Unauthorized => "You must be signed in to view this page.".to_string(),
            Self::Forbidden => "You are not allowed to perform this action.".to_string(),
            _ => "Something went wrong. Please try again later.".to_string(),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = format!(
            "<!DOCTYPE html><html><head><title>Error</title></head><body><h1>{}</h1><p>{}</p></body></html>",
            status.as_u16(),
            self.public_message()
        );

        (status, [("content-type", "text/html")], body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_found_has_404_status() {
        let err = Error::NotFound;

        assert_eq!(err.status_code(), StatusCode::NOT_FOUND);
        assert!(err.public_message().contains("not found"));
    }

    #[test]
    fn unauthorized_has_401_status() {
        let err = Error::Unauthorized;

        assert_eq!(err.status_code(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn database_error_maps_to_500() {
        let err = Error::Database(crate::db::DbError::UnsupportedOperation);

        assert_eq!(err.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(err.public_message().contains("Something went wrong"));
    }

    #[test]
    fn status_codes_and_public_messages_cover_all_variants() {
        let cases = [
            (Error::NotFound, StatusCode::NOT_FOUND, "not found"),
            (
                Error::Validation("bad".into()),
                StatusCode::UNPROCESSABLE_ENTITY,
                "check your input",
            ),
            (Error::Unauthorized, StatusCode::UNAUTHORIZED, "signed in"),
            (Error::Forbidden, StatusCode::FORBIDDEN, "not allowed"),
            (
                Error::Internal("oops".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
            ),
            (
                Error::View("bad".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
            ),
            (
                Error::Job("bad".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
            ),
        ];

        for (err, status, message) in cases {
            assert_eq!(err.status_code(), status);
            assert!(err.public_message().contains(message));
        }
    }

    #[test]
    fn rate_limit_error_converts_to_internal_error() {
        let err: Error = crate::auth::RateLimitError::Poisoned.into();

        assert!(matches!(err, Error::Internal(_)));
        assert_eq!(err.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn into_response_renders_html_with_status() {
        let response = Error::Forbidden.into_response();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(response.headers().get("content-type").unwrap(), "text/html");
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(body.contains("<h1>403</h1>"));
        assert!(body.contains("not allowed"));
    }
}
