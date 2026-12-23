//! Response wrapper and assertions for integration tests.

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Response, StatusCode, header};

/// A response wrapper for integration-test assertions.
pub struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl TestResponse {
    pub(crate) async fn new(response: Response<Body>) -> Result<Self, crate::Error> {
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .map_err(|err| {
                crate::Error::Internal(format!("failed to read response body: {err}"))
            })?;

        Ok(Self {
            status,
            headers,
            body,
        })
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
        assert_eq!(
            actual, value,
            "expected header {name} = {value:?}, got {actual:?}"
        );
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn accessors_and_assertions_cover_success_and_redirect() {
        let response = Response::builder()
            .status(StatusCode::CREATED)
            .header("x-test", "yes")
            .body(Body::from(r#"{"id": 1}"#))
            .unwrap();
        let test_response = TestResponse::new(response).await.unwrap();

        assert_eq!(test_response.status(), StatusCode::CREATED);
        assert_eq!(test_response.headers().get("x-test").unwrap(), "yes");
        assert_eq!(test_response.body(), &Bytes::from_static(br#"{"id": 1}"#));
        assert_eq!(test_response.text(), r#"{"id": 1}"#);
        assert_eq!(test_response.json::<serde_json::Value>().unwrap()["id"], 1);
        test_response
            .assert_created()
            .assert_header("x-test", "yes")
            .assert_contains("id")
            .assert_does_not_contain("missing");

        let ok = TestResponse::new(Response::new(Body::from("ok")))
            .await
            .unwrap();
        ok.assert_ok();

        let not_found = TestResponse::new(
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        not_found.assert_not_found();

        let redirect = TestResponse::new(
            Response::builder()
                .status(StatusCode::FOUND)
                .header(header::LOCATION, "/next")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        redirect.assert_redirect("/next");
    }
}
