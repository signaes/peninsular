//! Axum conversion for view responses.

use axum::body::Body;
use axum::http::header;
use axum::response::{IntoResponse, Response};

use super::page::render_nodes;
use super::{Fragment, Page, PageOrFragment};

fn html_response(status: axum::http::StatusCode, html: String) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(html))
        .expect("response builder is valid")
}

impl IntoResponse for Page {
    fn into_response(self) -> Response {
        let html = render_nodes(&self.nodes);
        html_response(self.status, html)
    }
}

impl IntoResponse for Fragment {
    fn into_response(self) -> Response {
        let html = render_nodes(&self.nodes);
        html_response(self.status, html)
    }
}

impl IntoResponse for PageOrFragment {
    fn into_response(self) -> Response {
        match self {
            Self::Page(page) => page.into_response(),
            Self::Fragment(fragment) => fragment.into_response(),
        }
    }
}
