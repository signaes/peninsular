//! Password reset flow with secure hashed tokens.
//!
//! The flow:
//!
//! 1. App looks up user by email and calls `ResetToken::generate()`.
//! 2. App stores the token hash via `ResetTokenStore::create()`.
//! 3. App emails the raw token to the user.
//! 4. User submits the raw token; app hashes it and looks it up via
//!    `ResetTokenStore::find_by_token_hash()`.
//! 5. If valid and unused, app updates the user's password hash and marks the
//!    token used.

use std::future::Future;
use std::str::FromStr;

use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};

use crate::db::{Database, DbError};

/// A raw password reset token.
///
/// This value is generated once and should only be shown to the user (usually
/// in an email). The hashed form is what gets stored in the database.
#[derive(Debug, Clone)]
pub struct ResetToken {
    token: String,
}

impl ResetToken {
    /// Generate a new random reset token and return it.
    ///
    /// The returned token is 32 bytes encoded as URL-safe base64 (43 chars).
    /// The caller is responsible for sending it to the user and for storing
    /// only `hash()` in the database.
    pub fn generate() -> Self {
        let bytes: Vec<u8> = (0..32).map(|_| rand::random()).collect();
        Self {
            token: base64_url_encode(&bytes),
        }
    }

    /// Hash the token for safe database storage.
    pub fn hash(&self) -> String {
        hash_token(&self.token)
    }

    /// Return the raw token string.
    ///
    /// Only expose this to the user who requested the reset.
    pub fn as_str(&self) -> &str {
        &self.token
    }
}

fn base64_url_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// A stored password reset token record.
#[derive(Debug, Clone)]
pub struct ResetTokenRecord {
    /// Hashed token value.
    pub token_hash: String,

    /// User id the token belongs to.
    pub user_id: String,

    /// When the token expires.
    pub expires_at: DateTime<Utc>,

    /// When the token was used, if it has been.
    pub used_at: Option<DateTime<Utc>>,
}

/// A user type that supports password reset.
pub trait PasswordResetUser: Sized + Send + Sync + 'static {
    /// The type used to identify the user.
    type Id: Send + Sync + Clone + FromStr + ToString + 'static;

    /// Return the user's id.
    fn id(&self) -> &Self::Id;

    /// Look up a user by email address.
    fn find_by_email(
        db: &Database,
        email: &str,
    ) -> impl Future<Output = Result<Option<Self>, DbError>> + Send;

    /// Look up a user by id.
    fn find_by_id(
        db: &Database,
        id: Self::Id,
    ) -> impl Future<Output = Result<Option<Self>, DbError>> + Send;

    /// Update the user's password hash.
    fn update_password_hash(
        &mut self,
        db: &Database,
        hash: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Optional hook called after a successful password change.
    ///
    /// Use this to invalidate existing sessions, bump an auth version counter,
    /// or emit audit events.
    fn after_password_change(
        &mut self,
        _db: &Database,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        async move { Ok(()) }
    }
}

/// Storage backend for password reset tokens.
pub trait ResetTokenStore: Send + Sync + 'static {
    /// Persist a new reset token.
    fn create(
        &self,
        db: &Database,
        user_id: &str,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Look up a token by its hash.
    fn find_by_token_hash(
        &self,
        db: &Database,
        token_hash: &str,
    ) -> impl Future<Output = Result<Option<ResetTokenRecord>, DbError>> + Send;

    /// Mark a token as used.
    fn mark_used(
        &self,
        db: &Database,
        token_hash: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// Default reset token lifetime: 1 hour.
pub const DEFAULT_RESET_TOKEN_TTL_MINUTES: i64 = 60;

/// Request a password reset for the user with the given email.
///
/// Returns the raw token on success. The caller must email it to the user.
/// Returns `Ok(None)` if no user was found so the endpoint does not leak
/// whether the email exists.
pub async fn request_reset<U, S>(
    db: &Database,
    store: &S,
    email: &str,
) -> Result<Option<ResetToken>, DbError>
where
    U: PasswordResetUser,
    S: ResetTokenStore,
{
    request_reset_at::<U, S>(db, store, email, Utc::now()).await
}

async fn request_reset_at<U, S>(
    db: &Database,
    store: &S,
    email: &str,
    now: DateTime<Utc>,
) -> Result<Option<ResetToken>, DbError>
where
    U: PasswordResetUser,
    S: ResetTokenStore,
{
    let Some(user) = U::find_by_email(db, email).await? else {
        return Ok(None);
    };

    let token = ResetToken::generate();
    let expires_at = now + Duration::minutes(DEFAULT_RESET_TOKEN_TTL_MINUTES);

    store
        .create(db, &user.id().to_string(), &token.hash(), expires_at)
        .await?;

    Ok(Some(token))
}

/// Reset a user's password using a raw token.
///
/// Returns `Ok(true)` if the token was valid and the password was updated.
/// Returns `Ok(false)` if the token was missing, expired, already used, or did
/// not match any user.
pub async fn reset_password<U, S>(
    db: &Database,
    store: &S,
    token: &str,
    password_hash: &str,
) -> Result<bool, DbError>
where
    U: PasswordResetUser,
    S: ResetTokenStore,
{
    reset_password_at::<U, S>(db, store, token, password_hash, Utc::now()).await
}

async fn reset_password_at<U, S>(
    db: &Database,
    store: &S,
    token: &str,
    password_hash: &str,
    now: DateTime<Utc>,
) -> Result<bool, DbError>
where
    U: PasswordResetUser,
    S: ResetTokenStore,
{
    let token_hash = hash_token(token);
    let Some(record) = store.find_by_token_hash(db, &token_hash).await? else {
        return Ok(false);
    };

    if record.used_at.is_some() || record.expires_at < now {
        return Ok(false);
    }

    let user_id = match record.user_id.parse::<U::Id>() {
        Ok(id) => id,
        Err(_) => return Ok(false),
    };

    let mut user = match U::find_by_id(db, user_id).await? {
        Some(user) => user,
        None => return Ok(false),
    };

    user.update_password_hash(db, password_hash).await?;
    user.after_password_change(db).await?;
    store.mark_used(db, &token_hash).await?;

    Ok(true)
}

/// Default SQLx implementation of `ResetTokenStore` for SQLite/Postgres.
///
/// Expects a table named `password_reset_tokens` with columns:
///
/// ```text
/// token_hash TEXT PRIMARY KEY
/// user_id    TEXT NOT NULL
/// expires_at TIMESTAMPTZ NOT NULL
/// used_at    TIMESTAMPTZ
/// created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
/// ```
#[derive(Debug, Clone, Default)]
pub struct SqlxResetTokenStore;

impl SqlxResetTokenStore {
    /// SQL to create the required table on SQLite.
    pub const SQLITE_SCHEMA: &'static str = r#"
        CREATE TABLE IF NOT EXISTS password_reset_tokens (
            token_hash TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            expires_at DATETIME NOT NULL,
            used_at DATETIME,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
    "#;

    /// SQL to create the required table on Postgres.
    pub const POSTGRES_SCHEMA: &'static str = r#"
        CREATE TABLE IF NOT EXISTS password_reset_tokens (
            token_hash TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            expires_at TIMESTAMPTZ NOT NULL,
            used_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );
    "#;
}

impl ResetTokenStore for SqlxResetTokenStore {
    async fn create(
        &self,
        db: &Database,
        user_id: &str,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), DbError> {
        match db {
            Database::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO password_reset_tokens (token_hash, user_id, expires_at) VALUES (?, ?, ?)",
                )
                .bind(token_hash)
                .bind(user_id)
                .bind(expires_at)
                .execute(pool)
                .await?;
            }
            Database::Postgres(_pool) => {
                return Err(DbError::UnsupportedOperation);
            }
        }

        Ok(())
    }

    async fn find_by_token_hash(
        &self,
        db: &Database,
        token_hash: &str,
    ) -> Result<Option<ResetTokenRecord>, DbError> {
        match db {
            Database::Sqlite(pool) => {
                let row: Option<ResetTokenRow> = sqlx::query_as(
                    "SELECT token_hash, user_id, expires_at, used_at FROM password_reset_tokens WHERE token_hash = ?",
                )
                .bind(token_hash)
                .fetch_optional(pool)
                .await?;

                Ok(row.map(Into::into))
            }
            Database::Postgres(_pool) => Err(DbError::UnsupportedOperation),
        }
    }

    async fn mark_used(&self, db: &Database, token_hash: &str) -> Result<(), DbError> {
        match db {
            Database::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE password_reset_tokens SET used_at = CURRENT_TIMESTAMP WHERE token_hash = ?",
                )
                .bind(token_hash)
                .execute(pool)
                .await?;
            }
            Database::Postgres(_pool) => {
                return Err(DbError::UnsupportedOperation);
            }
        }

        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct ResetTokenRow {
    token_hash: String,
    user_id: String,
    expires_at: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
}

impl From<ResetTokenRow> for ResetTokenRecord {
    fn from(row: ResetTokenRow) -> Self {
        Self {
            token_hash: row.token_hash,
            user_id: row.user_id,
            expires_at: row.expires_at,
            used_at: row.used_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[derive(Debug, Clone)]
    struct TestUser {
        id: String,
        _email: String,
        password_hash: String,
    }

    impl PasswordResetUser for TestUser {
        type Id = String;

        fn id(&self) -> &Self::Id {
            &self.id
        }

        async fn find_by_email(db: &Database, email: &str) -> Result<Option<Self>, DbError> {
            let Database::Sqlite(pool) = db else {
                return Err(DbError::UnsupportedOperation);
            };

            let row: Option<(String, String, String)> =
                sqlx::query_as("SELECT id, email, password_hash FROM test_users WHERE email = ?")
                    .bind(email)
                    .fetch_optional(pool)
                    .await?;

            Ok(row.map(|(id, email, password_hash)| Self {
                id,
                _email: email,
                password_hash,
            }))
        }

        async fn find_by_id(db: &Database, id: Self::Id) -> Result<Option<Self>, DbError> {
            let Database::Sqlite(pool) = db else {
                return Err(DbError::UnsupportedOperation);
            };

            let row: Option<(String, String, String)> =
                sqlx::query_as("SELECT id, email, password_hash FROM test_users WHERE id = ?")
                    .bind(id)
                    .fetch_optional(pool)
                    .await?;

            Ok(row.map(|(id, email, password_hash)| Self {
                id,
                _email: email,
                password_hash,
            }))
        }

        async fn update_password_hash(&mut self, db: &Database, hash: &str) -> Result<(), DbError> {
            let Database::Sqlite(pool) = db else {
                return Err(DbError::UnsupportedOperation);
            };

            sqlx::query("UPDATE test_users SET password_hash = ? WHERE id = ?")
                .bind(hash)
                .bind(&self.id)
                .execute(pool)
                .await?;

            self.password_hash = hash.to_string();
            Ok(())
        }
    }

    async fn setup_db() -> Database {
        let db = crate::testing::test_database().await.unwrap();
        let Database::Sqlite(pool) = &db else {
            panic!("expected sqlite");
        };

        sqlx::query(
            "CREATE TABLE test_users (
                id TEXT PRIMARY KEY,
                email TEXT NOT NULL UNIQUE,
                password_hash TEXT NOT NULL
            )",
        )
        .execute(pool)
        .await
        .unwrap();

        sqlx::query(SqlxResetTokenStore::SQLITE_SCHEMA)
            .execute(pool)
            .await
            .unwrap();

        sqlx::query("INSERT INTO test_users (id, email, password_hash) VALUES ('u1', 'ada@example.com', 'old-hash')")
            .execute(pool)
            .await
            .unwrap();

        db
    }

    #[test]
    fn reset_token_generates_unique_values() {
        let a = ResetToken::generate();
        let b = ResetToken::generate();

        assert_ne!(a.as_str(), b.as_str());
        assert!(!a.as_str().is_empty());
    }

    #[test]
    fn token_hash_is_consistent() {
        let token = ResetToken::generate();
        assert_eq!(token.hash(), hash_token(token.as_str()));
    }

    #[tokio::test]
    async fn request_reset_returns_token_for_existing_user() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;

        let token = request_reset::<TestUser, _>(&db, &store, "ada@example.com")
            .await
            .unwrap();

        assert!(token.is_some());
    }

    #[tokio::test]
    async fn request_reset_returns_none_for_unknown_user() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;

        let token = request_reset::<TestUser, _>(&db, &store, "nobody@example.com")
            .await
            .unwrap();

        assert!(token.is_none());
    }

    #[tokio::test]
    async fn reset_password_updates_hash_for_valid_token() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;

        let token = request_reset::<TestUser, _>(&db, &store, "ada@example.com")
            .await
            .unwrap()
            .unwrap();

        let success = reset_password::<TestUser, _>(&db, &store, token.as_str(), "new-hash")
            .await
            .unwrap();

        assert!(success);

        let user = TestUser::find_by_email(&db, "ada@example.com")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(user.password_hash, "new-hash");
    }

    #[tokio::test]
    async fn reset_password_fails_for_expired_token() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;
        let issued_at = Utc::now();

        let token = request_reset_at::<TestUser, _>(&db, &store, "ada@example.com", issued_at)
            .await
            .unwrap()
            .unwrap();
        let expired_at = issued_at + Duration::minutes(DEFAULT_RESET_TOKEN_TTL_MINUTES + 1);

        let success =
            reset_password_at::<TestUser, _>(&db, &store, token.as_str(), "new-hash", expired_at)
                .await
                .unwrap();

        assert!(!success);
    }

    #[tokio::test]
    async fn reset_password_fails_for_unknown_token_and_invalid_user_id() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;

        assert!(
            !reset_password::<TestUser, _>(&db, &store, "missing-token", "new-hash")
                .await
                .unwrap()
        );

        let token = ResetToken::generate();
        let expires_at = Utc::now() + Duration::minutes(10);
        store
            .create(&db, "not-a-user-id", &token.hash(), expires_at)
            .await
            .unwrap();

        assert!(
            !reset_password::<TestUser, _>(&db, &store, token.as_str(), "new-hash")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn reset_password_fails_when_user_no_longer_exists() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;
        let token = ResetToken::generate();
        let expires_at = Utc::now() + Duration::minutes(10);
        store
            .create(&db, "999", &token.hash(), expires_at)
            .await
            .unwrap();

        assert!(
            !reset_password::<TestUser, _>(&db, &store, token.as_str(), "new-hash")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn sqlite_store_rejects_postgres_database() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let store = SqlxResetTokenStore;
        let expires_at = Utc::now();

        assert!(matches!(
            store.create(&db, "u1", "hash", expires_at).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            store.find_by_token_hash(&db, "hash").await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            store.mark_used(&db, "hash").await,
            Err(DbError::UnsupportedOperation)
        ));
    }

    #[tokio::test]
    async fn reset_password_fails_for_reused_token() {
        let db = setup_db().await;
        let store = SqlxResetTokenStore;

        let token = request_reset::<TestUser, _>(&db, &store, "ada@example.com")
            .await
            .unwrap()
            .unwrap();

        reset_password::<TestUser, _>(&db, &store, token.as_str(), "new-hash")
            .await
            .unwrap();

        let second = reset_password::<TestUser, _>(&db, &store, token.as_str(), "another-hash")
            .await
            .unwrap();

        assert!(!second);
    }
}
