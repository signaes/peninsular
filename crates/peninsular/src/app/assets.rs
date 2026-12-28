//! Default mount for built view assets under `<views root>/dist`.
//!
//! The mount is the router's fallback, so any route the application mounts
//! itself wins, including routes under `/static/` and `/insular-tokens.css`.

use std::path::{Component, Path, PathBuf};

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use super::AppState;

/// Extension-to-content-type table for built assets.
const CONTENT_TYPES: &[(&str, &str)] = &[
    ("css", "text/css"),
    ("js", "text/javascript"),
    ("mjs", "text/javascript"),
    ("json", "application/json"),
    ("map", "application/json"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("ico", "image/x-icon"),
    ("wasm", "application/wasm"),
    ("html", "text/html; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
];

/// Serve a built view asset, or answer 404 when it is absent.
pub(crate) async fn serve(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::NOT_FOUND.into_response();
    }

    let manifest = state.view.manifest();
    let Some(relative) = manifest.resolve_request_path(uri.path()) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(path) = dist_file_path(state.view.root(), &relative) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Ok(bytes) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let body = match method {
        Method::HEAD => Body::empty(),
        _ => Body::from(bytes),
    };

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type_for(&path))],
        body,
    )
        .into_response()
}

/// Join a relative asset path under `<views root>/dist`, rejecting traversal.
fn dist_file_path(views_root: &Path, relative: &str) -> Option<PathBuf> {
    let relative_path = Path::new(relative);
    let is_safe = !relative.is_empty()
        && relative_path
            .components()
            .all(|component| matches!(component, Component::Normal(_)));

    is_safe.then(|| views_root.join("dist").join(relative_path))
}

/// Content type for a built asset, keyed by its file extension.
fn content_type_for(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    CONTENT_TYPES
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(extension))
        .map(|(_, content_type)| *content_type)
        .unwrap_or("application/octet-stream")
}

#[cfg(test)]
mod tests;
