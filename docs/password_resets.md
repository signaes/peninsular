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

A typical password reset controller has four actions:

```rust
use axum::extract::{Extension, Form, Path, State};
use axum::response::{Redirect, Response};
use peninsular::auth::{request_reset, reset_password, SqlxResetTokenStore};
use peninsular::{AppState, ControllerContext, Email, Error, StdoutEmailSender};

pub async fn create_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Form(form): Form<RequestResetForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();

    let token = request_reset::<User, _>(&db, &SqlxResetTokenStore, &form.email)
        .await
        .map_err(Error::Database)?;

    if let Some(token) = token {
        let email = Email::new(&form.email, "app@example.com", "Reset your password")
            .with_body(format!("http://127.0.0.1:3000/password_resets/{}/edit", token.as_str()));

        let _ = StdoutEmailSender::new().send(email).await;
    }

    // Always redirect with the same message so the endpoint does not leak
    // whether the email exists.
    Ok(Redirect::to("/password_resets/new?sent=true").into_response())
}

pub async fn update_handler(
    State(state): State<AppState>,
    Extension(session): Extension<peninsular::Session>,
    Path(token): Path<String>,
    Form(form): Form<ResetPasswordForm>,
) -> Result<Response, Error> {
    let db = state.db.clone();

    if form.password != form.password_confirmation {
        // render form again with an error
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, "Passwords do not match").into_response());
    }

    let hash = hash_password(&form.password).map_err(|e| Error::Internal(e.to_string()))?;

    let success = reset_password::<User, _>(&db, &SqlxResetTokenStore, &token, &hash)
        .await
        .map_err(Error::Database)?;

    if !success {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, "Invalid or expired token").into_response());
    }

    Ok(Redirect::to("/password_resets/new?reset=true").into_response())
}
```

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

  <form method="post" action="/password_resets/{{ token }}">
    <input type="hidden" name="_method" value="put" />
    <input type="hidden" name="csrf_token" value="{{ csrf_token }}" />
    <label for="password">New password</label>
    <input type="password" name="password" id="password" required />
    <label for="password_confirmation">Confirm password</label>
    <input type="password" name="password_confirmation" id="password_confirmation" required />
    <button type="submit">Update password</button>
  </form>
</main>
```

## Security notes

- `request_reset` returns `None` when the email is unknown. Always redirect with
the same message so the endpoint does not leak account existence.
- Tokens are single-use and expire after a configured TTL.
- Invalidate existing sessions after a successful reset by implementing
`AuthVersion` and incrementing `auth_version` inside `update_password_hash`, or
by calling `increment_auth_version` after `reset_password`.
- Use HTTPS in production so reset links are not intercepted.

## Testing

Use `TestApp` and `request_reset` directly to create a token in tests:

```rust
use peninsular::{SqlxResetTokenStore, TestApp};
use peninsular::auth::request_reset;

let token = request_reset::<User, _>(app.db(), &SqlxResetTokenStore, "ada@example.com")
    .await
    .unwrap()
    .expect("user exists");

let response = app
    .put_form(&format!("/password_resets/{}", token.as_str()), &[("password", "new"), ("password_confirmation", "new")])
    .await
    .unwrap();

response.assert_redirect("/password_resets/new?reset=true");
```
