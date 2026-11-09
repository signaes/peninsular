//! Password reset controller.
//!
//! Routes:
//!
//! - `GET /password_resets/new` — show form to enter email address.
//! - `POST /password_resets` — send reset email (idempotent: same response
//!   whether the email exists or not).
//! - `GET /password_resets/:token/edit` — show form to enter new password.
//! - `PUT /password_resets/:token` — update the password.

use axum::extract::{Extension, Form, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use peninsular::auth::{request_reset, reset_password};
use peninsular::{
    AppState, ControllerContext, Email, EmailSender, Error, SqlxResetTokenStore, StdoutEmailSender,
};
use serde::Deserialize;

use crate::models::user::{User, hash_password};

/// Form submitted from `/password_resets/new`.
#[derive(Debug, Deserialize)]
pub struct RequestResetForm {
    email: String,
}

/// Form submitted from `/password_resets/:token/edit`.
#[derive(Debug, Deserialize)]
pub struct ResetPasswordForm {
    password: String,
    password_confirmation: String,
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
        }),
    )?;

    Ok(page.into_response())
}

pub async fn create_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Form(form): Form<RequestResetForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let _ctx = ControllerContext::new(state, session);

    let token = request_reset::<User, _>(&db, &SqlxResetTokenStore, &form.email)
        .await
        .map_err(Error::Database)?;

    if let Some(token) = token {
        let email = Email::new(&form.email, "noreply@example.com", "Reset your password")
            .with_body(format!(
                "Click the link to reset your password: /password_resets/{}/edit",
                token.as_str()
            ));

        let sender = StdoutEmailSender::new();
        let _ = sender.send(email).await;
    }

    // Always redirect with the same message so the endpoint does not leak
    // whether the email exists.
    Ok(Redirect::to("/password_resets/new?sent=true").into_response())
}

pub async fn edit_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Path(token): Path<String>,
) -> Result<Response, Error> {
    let ctx = ControllerContext::new(state, session);
    let page = ctx.view().render_page(
        "password_resets/edit",
        serde_json::json!({
            "title": "Choose a new password",
            "token": token,
        }),
    )?;

    Ok(page.into_response())
}

pub async fn update_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Path(token): Path<String>,
    Form(form): Form<ResetPasswordForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let _ctx = ControllerContext::new(state, session);

    if form.password != form.password_confirmation {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, "Passwords do not match").into_response());
    }

    let password_hash =
        hash_password(&form.password).map_err(|err| Error::Internal(err.to_string()))?;

    let success = reset_password::<User, _>(&db, &SqlxResetTokenStore, &token, &password_hash)
        .await
        .map_err(Error::Database)?;

    if !success {
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid or expired reset token",
        )
            .into_response());
    }

    Ok(Redirect::to("/password_resets/new?reset=true").into_response())
}
