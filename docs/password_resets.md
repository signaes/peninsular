# Password resets

Peninsular ships with a scaffoldable password reset flow similar to Rails and
Django: a user enters their email, the framework generates a secure single-use
token, and a link lets them choose a new password.

## What is included

- `PasswordResetUser` trait — implemented by your `User` model.
- `SqlxResetTokenStore` — SQLx-backed token storage (SQLite in M0).
- `request_reset` — creates a token and returns it so you can send email.
- `reset_password` — validates a token and updates the password hash.
- Token expiration and one-time use by default.
- Optional `after_password_change` hook to invalidate sessions by bumping the
  user's `auth_version`.

## Model setup

Add the columns to your user model and implement `PasswordResetUser`:

```rust
use peninsular::auth::{AuthVersion, PasswordResetUser};
use peninsular::db::{Database, DbError};

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, peninsular::CrudModel)]
#[table = "users"]
pub struct User {
    #[primary_key]
    pub id: i64,
    pub email: String,
    pub password_hash: String,
    pub auth_version: i64,
}

impl PasswordResetUser for User {
    type Id = i64;

    fn id(&self) -> &Self::Id { &self.id }

    async fn find_by_email(db: &Database, email: &str) -> Result<Option<Self>, DbError> {
        let Database::Sqlite(pool) = db else { return Err(DbError::UnsupportedOperation); };
        sqlx::query_as("SELECT * FROM users WHERE email = ?")
            .bind(email)
            .fetch_optional(pool)
            .await
    }

    async fn find_by_id(db: &Database, id: Self::Id) -> Result<Option<Self>, DbError> {
        let Database::Sqlite(pool) = db else { return Err(DbError::UnsupportedOperation); };
        sqlx::query_as("SELECT * FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    async fn update_password_hash(&mut self, db: &Database, hash: &str) -> Result<(), DbError> {
        let Database::Sqlite(pool) = db else { return Err(DbError::UnsupportedOperation); };
        sqlx::query("UPDATE users SET password_hash = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(hash)
            .bind(self.id)
            .execute(pool)
            .await?;
        self.password_hash = hash.to_string();
        Ok(())
    }

    async fn after_password_change(&mut self, db: &Database) -> Result<(), DbError> {
        self.increment_auth_version(db).await
    }
}
```

`AuthVersion` is optional but recommended: incrementing it invalidates all
existing sessions when the password changes.

## Migrations

Create a migration that adds the `users` table and a `password_reset_tokens`
table:

```sql
-- migrations/sqlite/002_add_users_and_reset_tokens.sql
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    auth_version INTEGER NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS password_reset_tokens (
    token TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at DATETIME NOT NULL,
    used_at DATETIME,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_password_reset_tokens_user_id ON password_reset_tokens(user_id);
```

Add the equivalent under `migrations/postgres/` if you plan to migrate later.

## Controller

A typical password reset controller uses `CsrfForm` to verify the CSRF token
automatically and keeps the reset token out of the URL path on update:

```rust
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use peninsular::auth::{check_password_reset, request_reset, reset_password};
use peninsular::{
    AppState, ControllerContext, CsrfForm, Email, EmailSender, Error, HasCsrfToken,
    SqlxResetTokenStore, StdoutEmailSender,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct RequestResetForm {
    csrf_token: String,
    email: String,
}

impl HasCsrfToken for RequestResetForm {
    fn csrf_token(&self) -> &str { &self.csrf_token }
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordForm {
    csrf_token: String,
    token: String,
    password: String,
    password_confirmation: String,
}

impl HasCsrfToken for ResetPasswordForm {
    fn csrf_token(&self) -> &str { &self.csrf_token }
}

pub async fn create_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    CsrfForm(form): CsrfForm<RequestResetForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let rate_limiter = state.rate_limiter.clone();

    if !check_password_reset(&*rate_limiter, &form.email).await? {
        return Ok((StatusCode::TOO_MANY_REQUESTS, "Too many requests.").into_response());
    }

    let token = request_reset::<User, _>(&db, &SqlxResetTokenStore, &form.email)
        .await
        .map_err(Error::Database)?;

    if let Some(token) = token {
        let email = Email::new(&form.email, "app@example.com", "Reset your password")
            .with_body(format!(
                "http://127.0.0.1:3000/password_resets/edit?token={}",
                token.as_str()
            ));

        if let Err(err) = StdoutEmailSender::new().send(email).await {
            tracing::error!("failed to send password reset email: {err}");
            session.flash("Unable to send reset email. Please try again later.");
            return Ok(Redirect::to("/password_resets/new?error=email").into_response());
        }
    }

    Ok(Redirect::to("/password_resets/new?sent=true").into_response())
}

pub async fn update_handler(
    State(state): State<AppState>,
    CsrfForm(form): CsrfForm<ResetPasswordForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();
    let rate_limiter = state.rate_limiter.clone();

    if !check_password_reset(&*rate_limiter, &form.token).await? {
        return Ok((StatusCode::TOO_MANY_REQUESTS, "Too many requests.").into_response());
    }

    if form.password != form.password_confirmation {
        return Ok(Redirect::to(&format!(
            "/password_resets/edit?token={}&error_match=true",
            form.token
        )).into_response());
    }

    if form.password.len() < 8 {
        return Ok(Redirect::to(&format!(
            "/password_resets/edit?token={}&error_length=true",
            form.token
        )).into_response());
    }

    let hash = hash_password(&form.password).map_err(|e| Error::Internal(e.to_string()))?;

    let success = reset_password::<User, _>(&db, &SqlxResetTokenStore, &form.token, &hash)
        .await
        .map_err(Error::Database)?;

    if !success {
        return Ok(Redirect::to("/password_resets/new?error=token").into_response());
    }

    Ok(Redirect::to("/password_resets/new?reset=true").into_response())
}
```

## Routes

Because HTML forms only support `GET` and `POST`, Peninsular includes a
`_method` form-field override middleware. Mount the routes like this:

```rust
use axum::routing::{get, post, put};

app.route("/password_resets/new", get(password_resets::new_handler))
   .route("/password_resets", post(password_resets::create_handler))
   .route("/password_resets/edit", get(password_resets::edit_handler))
   .route("/password_resets", put(password_resets::update_handler));
```

The update form submits `POST /password_resets` with a hidden `_method=put`
field, which the framework rewrites to `PUT` before routing.

## Views

`app/views/pages/password_resets/new.html`:

```html
<main>
  <h1>Reset password</h1>

  <form method="post" action="/password_resets">
    <input type="hidden" name="csrf_token" value="{{ csrf_token }}" />
    <label for="email">Email</label>
    <input type="email" name="email" id="email" required />
    <button type="submit">Send reset link</button>
  </form>
</main>
```

`app/views/pages/password_resets/edit.html`:

```html
<main>
  <h1>Choose a new password</h1>

  <form method="post" action="/password_resets">
    <input type="hidden" name="_method" value="put" />
    <input type="hidden" name="csrf_token" value="{{ csrf_token }}" />
    <input type="hidden" name="token" value="{{ token }}" />

    <label for="password">New password</label>
    <input type="password" name="password" id="password" required minlength="8" />

    <label for="password_confirmation">Confirm password</label>
    <input type="password" name="password_confirmation" id="password_confirmation" required minlength="8" />

    <button type="submit">Update password</button>
  </form>
</main>
```

## Security notes

- `request_reset` returns `None` when the email is unknown. Always redirect with
the same message so the endpoint does not leak account existence.
- Tokens are single-use and expire after a configured TTL.
- The reset token appears only in the `GET` link and in a hidden form field; it
is never present in the update URL path. This reduces exposure in server logs,
browser history, and `Referer` headers.
- Use `CsrfForm` for every state-changing form so the token is verified
automatically.
- Rate-limit both the request and update endpoints. `AppState` includes a
default `MemoryRateLimiter`; production apps behind multiple instances should
swap it for a store-backed limiter.
- Invalidate existing sessions after a successful reset by implementing
`after_password_change` and incrementing `auth_version`.
- Use HTTPS in production so reset links and session cookies are not intercepted.

## Testing

Use `TestApp::csrf_token` and `TestApp::with_cookie` to preserve a session and
its CSRF token across requests:

```rust
use peninsular::{SqlxResetTokenStore, TestApp};
use peninsular::auth::request_reset;

let app = TestApp::new_in(".").await.unwrap();
let (csrf_token, cookie) = app.csrf_token();
let app = app.with_cookie(cookie);

let token = request_reset::<User, _>(app.db(), &SqlxResetTokenStore, "ada@example.com")
    .await
    .unwrap()
    .expect("user exists");

let response = app
    .put_form(
        "/password_resets",
        &[
            ("csrf_token", csrf_token),
            ("token", token.as_str().to_string()),
            ("password", "new-password".to_string()),
            ("password_confirmation", "new-password".to_string()),
        ],
    )
    .await
    .unwrap();

response.assert_redirect("/password_resets/new?reset=true");
```
