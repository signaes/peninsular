//! Password reset controller.
//!
//! Routes:
//!
//! - `GET /password_resets/new` — show form to enter email address.
//! - `POST /password_resets` — send reset email (idempotent: same response
//!   whether the email exists or not).
//! - `GET /password_resets/edit?token=...` — show form to enter new password.
//! - `PUT /password_resets` — update the password using the hidden token.

use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use peninsular::auth::{check_password_reset, request_reset, reset_password};
use peninsular::{
    AppState, ControllerContext, CsrfForm, Email, EmailSender, Error, HasCsrfToken,
    SqlxResetTokenStore, StdoutEmailSender,
};
use serde::Deserialize;

use crate::models::user::{User, hash_password};

/// Form submitted from `/password_resets/new`.
#[derive(Debug, Deserialize)]
pub struct RequestResetForm {
    csrf_token: String,
    email: String,
}

impl HasCsrfToken for RequestResetForm {
    fn csrf_token(&self) -> &str {
        &self.csrf_token
    }
}

/// Form submitted from `/password_resets/edit`.
#[derive(Debug, Deserialize)]
pub struct ResetPasswordForm {
    csrf_token: String,
    token: String,
    password: String,
    password_confirmation: String,
}

impl HasCsrfToken for ResetPasswordForm {
    fn csrf_token(&self) -> &str {
        &self.csrf_token
    }
}

/// Query parameters for `/password_resets/edit`.
#[derive(Debug, Deserialize, Default)]
pub struct EditQuery {
    token: Option<String>,
}

pub async fn new_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
) -> Result<Response, Error> {
    let ctx = ControllerContext::new(state, session);
    let page = ctx.view().render_page(
        "password_resets/new",
        serde_json::json!({
            "title": "Reset password",
            "csrf_token": ctx.csrf_token(),
        }),
    )?;

    Ok(page.into_response())
}

pub async fn create_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    CsrfForm(form): CsrfForm<RequestResetForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let rate_limiter = state.rate_limiter.clone();

    if !check_password_reset(&*rate_limiter, &form.email).await? {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests. Try again later.",
        )
            .into_response());
    }

    let token = request_reset::<User, _>(&db, &SqlxResetTokenStore, &form.email)
        .await
        .map_err(Error::Database)?;

    if let Some(token) = token
        && let Err(response) = deliver_reset_email(&session, &form.email, &token).await
    {
        return Ok(response);
    }

    // Always redirect with the same message so the endpoint does not leak
    // whether the email exists.
    Ok(Redirect::to("/password_resets/new?sent=true").into_response())
}

async fn deliver_reset_email(
    session: &peninsular::Session,
    recipient: &str,
    token: &peninsular::auth::ResetToken,
) -> Result<(), Response> {
    let email =
        Email::new(recipient, "noreply@example.com", "Reset your password").with_body(format!(
            "Click the link to reset your password: /password_resets/edit?token={}",
            token.as_str()
        ));

    let sender = StdoutEmailSender::new();
    if let Err(err) = sender.send(email).await {
        tracing::error!("failed to send password reset email: {err}");
        session.flash("Unable to send reset email. Please try again later.");
        return Err(Redirect::to("/password_resets/new?error=email").into_response());
    }

    Ok(())
}

pub async fn edit_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Query(query): Query<EditQuery>,
) -> Result<Response, Error> {
    let ctx = ControllerContext::new(state, session);
    let token = query.token.unwrap_or_default();

    let page = ctx.view().render_page(
        "password_resets/edit",
        serde_json::json!({
            "title": "Choose a new password",
            "token": token,
            "csrf_token": ctx.csrf_token(),
        }),
    )?;

    Ok(page.into_response())
}

pub async fn update_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    CsrfForm(form): CsrfForm<ResetPasswordForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let rate_limiter = state.rate_limiter.clone();

    if !check_password_reset(&*rate_limiter, &form.token).await? {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests. Try again later.",
        )
            .into_response());
    }

    if form.password != form.password_confirmation {
        return Ok(Redirect::to(&format!(
            "/password_resets/edit?token={}&error_match=true",
            form.token
        ))
        .into_response());
    }

    if form.password.len() < 8 {
        return Ok(Redirect::to(&format!(
            "/password_resets/edit?token={}&error_length=true",
            form.token
        ))
        .into_response());
    }

    let password_hash =
        hash_password(&form.password).map_err(|err| Error::Internal(err.to_string()))?;

    let success = reset_password::<User, _>(&db, &SqlxResetTokenStore, &form.token, &password_hash)
        .await
        .map_err(Error::Database)?;

    if !success {
        session.flash("Invalid or expired reset token.");
        return Ok(Redirect::to("/password_resets/new?error=token").into_response());
    }

    Ok(Redirect::to("/password_resets/new?reset=true").into_response())
}
