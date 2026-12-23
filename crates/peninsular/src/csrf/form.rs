//! CSRF-aware form extractors.
//!
//! Use [`CsrfForm`] in place of Axum's [`Form`] for any state-changing HTML
//! form. The extractor validates the submitted `csrf_token` field against the
//! session before returning the deserialized form.

use axum::body::Body;
use axum::extract::{Form, FromRequest};
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;

use crate::csrf::Csrf;
use crate::session::Session;

/// A form type that carries a CSRF token field.
///
/// Implement this trait on the struct deserialized by [`CsrfForm`]. The
/// `csrf_token` field can be named anything; the trait only requires a way to
/// read the submitted value.
pub trait HasCsrfToken {
    /// Return the submitted CSRF token.
    fn csrf_token(&self) -> &str;
}

/// A form extractor that validates the CSRF token before returning the form.
///
/// ```rust,ignore
/// #[derive(Debug, Deserialize)]
/// struct SignInForm {
///     csrf_token: String,
///     email: String,
///     password: String,
/// }
///
/// impl HasCsrfToken for SignInForm {
///     fn csrf_token(&self) -> &str { &self.csrf_token }
/// }
///
/// async fn create(
///     State(state): State<AppState>,
///     Extension(session): Extension<Session>,
///     CsrfForm(form): CsrfForm<SignInForm>,
/// ) -> Result<Response, Error> {
///     // form has been verified
/// }
/// ```
#[derive(Debug, Clone)]
pub struct CsrfForm<T>(pub T);

impl<T, S> FromRequest<S> for CsrfForm<T>
where
    T: DeserializeOwned + HasCsrfToken,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request<Body>, state: &S) -> Result<Self, Self::Rejection> {
        let (parts, body) = req.into_parts();
        let method = parts.method.clone();
        let session = parts
            .extensions
            .get::<Session>()
            .cloned()
            .unwrap_or_default();

        let req = Request::from_parts(parts, body);
        let Form(form) = Form::<T>::from_request(req, state)
            .await
            .map_err(|err| err.into_response())?;

        let csrf = Csrf::new();
        if !csrf.verify(&session, form.csrf_token(), &method) {
            return Err((StatusCode::FORBIDDEN, "invalid or missing csrf token").into_response());
        }

        Ok(CsrfForm(form))
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize)]
    struct SignInForm {
        csrf_token: String,
        email: String,
    }

    impl HasCsrfToken for SignInForm {
        fn csrf_token(&self) -> &str {
            &self.csrf_token
        }
    }

    fn form_request(session: Option<Session>, body: &str) -> Request<Body> {
        let mut request = Request::builder()
            .method("POST")
            .header(
                axum::http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(Body::from(body.to_string()))
            .unwrap();

        if let Some(session) = session {
            request.extensions_mut().insert(session);
        }

        request
    }

    #[tokio::test]
    async fn accepts_valid_token_and_rejects_invalid_or_malformed_forms() {
        let session = Session::default();
        let token = Csrf::new().token(&session);
        let valid = format!("csrf_token={token}&email=ada%40example.com");

        let form =
            CsrfForm::<SignInForm>::from_request(form_request(Some(session.clone()), &valid), &())
                .await
                .unwrap();
        assert_eq!(form.0.email, "ada@example.com");

        let invalid = CsrfForm::<SignInForm>::from_request(
            form_request(Some(session), "csrf_token=wrong&email=a"),
            &(),
        )
        .await
        .unwrap_err();
        assert_eq!(invalid.status(), StatusCode::FORBIDDEN);

        let no_session = CsrfForm::<SignInForm>::from_request(
            form_request(None, &format!("csrf_token={token}&email=a")),
            &(),
        )
        .await
        .unwrap_err();
        assert_eq!(no_session.status(), StatusCode::FORBIDDEN);

        let malformed = CsrfForm::<SignInForm>::from_request(form_request(None, "csrf_token"), &())
            .await
            .unwrap_err();
        assert!(malformed.status().is_client_error());
    }
}
