//! Rails-style `_method` form field override.
//!
//! HTML forms can only use `GET` and `POST`. This middleware lets a form submit
//! `POST` with a hidden `_method` field set to `put`, `patch`, or `delete`, and
//! rewrites the request method before routing sees it.
//!
//! Only `application/x-www-form-urlencoded` bodies are inspected. Multipart
//! forms are passed through unchanged.

use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;

/// Middleware that rewrites `POST` requests carrying an `_method` form field.
pub async fn method_override_layer(req: Request<Body>, next: Next) -> Response {
    if req.method() != Method::POST {
        return next.run(req).await;
    }

    let content_type = req
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    if !content_type.starts_with("application/x-www-form-urlencoded") {
        return next.run(req).await;
    }

    let (parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, usize::MAX).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let req = Request::from_parts(parts, Body::empty());
            return next.run(req).await;
        }
    };

    let body_str = String::from_utf8_lossy(&bytes);
    let method = serde_urlencoded::from_str::<Vec<(String, String)>>(&body_str)
        .ok()
        .and_then(|pairs| {
            pairs
                .into_iter()
                .find(|(key, _)| key == "_method")
                .map(|(_, value)| value.to_uppercase())
        })
        .and_then(|value| match value.as_str() {
            "PUT" => Some(Method::PUT),
            "PATCH" => Some(Method::PATCH),
            "DELETE" => Some(Method::DELETE),
            _ => None,
        });

    let mut new_parts = parts;
    if let Some(method) = method {
        new_parts.method = method;
    }

    let req = Request::from_parts(new_parts, Body::from(bytes));
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::Method;
    use axum::routing::any;
    use tower::ServiceExt;

    use super::*;

    async fn echo(method: Method, body: String) -> String {
        format!("{method}:{body}")
    }

    fn app() -> Router {
        Router::new()
            .route("/", any(echo))
            .layer(axum::middleware::from_fn(method_override_layer))
    }

    async fn send(method: Method, content_type: Option<&str>, body: &str) -> String {
        let mut builder = Request::builder().method(method).uri("/");
        if let Some(content_type) = content_type {
            builder = builder.header(axum::http::header::CONTENT_TYPE, content_type);
        }
        let response = app()
            .oneshot(builder.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn leaves_get_and_non_form_posts_unchanged() {
        assert_eq!(send(Method::GET, None, "").await, "GET:");
        assert_eq!(
            send(Method::POST, Some("text/plain"), "_method=put").await,
            "POST:_method=put"
        );
    }

    #[tokio::test]
    async fn rewrites_form_posts_with_valid_method_override() {
        let content_type = Some("application/x-www-form-urlencoded");

        assert_eq!(
            send(Method::POST, content_type, "_method=put&title=Hi").await,
            "PUT:_method=put&title=Hi"
        );
        assert_eq!(
            send(Method::POST, content_type, "_method=PATCH").await,
            "PATCH:_method=PATCH"
        );
        assert_eq!(
            send(Method::POST, content_type, "_method=nope").await,
            "POST:_method=nope"
        );
        assert_eq!(
            send(Method::POST, content_type, "_method=get").await,
            "POST:_method=get"
        );
        assert_eq!(
            send(Method::POST, content_type, "_method=delete").await,
            "DELETE:_method=delete"
        );
        assert_eq!(
            send(Method::POST, content_type, "title=Hi").await,
            "POST:title=Hi"
        );
    }
}
