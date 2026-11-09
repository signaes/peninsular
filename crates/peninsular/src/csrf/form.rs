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
