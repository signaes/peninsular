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
        .and_then(|value| value.parse::<Method>().ok());

    let mut new_parts = parts;
    if let Some(method) = method {
        new_parts.method = method;
    }

    let req = Request::from_parts(new_parts, Body::from(bytes));
    next.run(req).await
}
