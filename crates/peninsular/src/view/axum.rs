//! Axum conversion for view responses.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::page::render_nodes;
use super::{Fragment, Page, PageOrFragment};

fn html_response(status: StatusCode, html: String) -> Response {
    let mut response = Response::new(Body::from(html));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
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
