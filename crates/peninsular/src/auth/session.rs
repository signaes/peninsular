//! Session invalidation support.
//!
//! Two mechanisms are provided:
//!
//! 1. **Auth version** (default, no extra table): every user has a monotonic
//!    `auth_version` counter. `sign_in` stores the current version in the
//!    session cookie. `sign_out_all` increments the counter, invalidating all
//!    existing sessions because their stored version no longer matches.
//!
//! 2. **Session store** (optional): track individual server-side sessions in a
//!    `sessions` table. This lets apps list active sessions and revoke them
//!    individually.

use std::future::Future;

use chrono::{DateTime, Utc};

use crate::db::{Database, DbError};
use crate::session::Session;

/// A user type that supports auth-version invalidation.
pub trait AuthVersion: Sized + Send + Sync + 'static {
    /// Return the current auth version.
    fn auth_version(&self) -> i64;

    /// Increment the auth version in the database.
    fn increment_auth_version(
        &mut self,
        db: &Database,
    ) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// A tracked server-side session record.
#[derive(Debug, Clone)]
pub struct SessionRecord {
    /// Session identifier stored in the cookie.
    pub id: String,

    /// User id the session belongs to.
    pub user_id: String,

    /// When the session expires.
    pub expires_at: DateTime<Utc>,

    /// When the session was invalidated, if it has been.
    pub invalidated_at: Option<DateTime<Utc>>,
}

/// Storage backend for tracked server-side sessions.
pub trait SessionStore: Send + Sync + 'static {
    /// Create a new tracked session and return its id.
    fn create(
        &self,
        db: &Database,
        user_id: &str,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<String, DbError>> + Send;

    /// Find a session by id.
    fn find_by_id(
        &self,
        db: &Database,
        session_id: &str,
    ) -> impl Future<Output = Result<Option<SessionRecord>, DbError>> + Send;

    /// Invalidate a single session.
    fn invalidate(
        &self,
        db: &Database,
        session_id: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send;

    /// Invalidate all sessions for a user.
    fn invalidate_all_for_user(
        &self,
        db: &Database,
        user_id: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// Sign in with a tracked server-side session.
///
/// Creates a session record, stores the session id in the cookie, and also
/// stores the user's auth version so both invalidation mechanisms work.
pub async fn sign_in_tracked<Store: SessionStore>(
    session: &Session,
    db: &Database,
    store: &Store,
    user_id: impl ToString,
    auth_version: i64,
    expires_at: DateTime<Utc>,
) -> Result<(), DbError> {
    let session_id = store.create(db, &user_id.to_string(), expires_at).await?;
    session.set("session_id", session_id);
    session.set("user_id", user_id.to_string());
    session.set("auth_version", auth_version.to_string());
    crate::csrf::Csrf::new().rotate(session);
    Ok(())
}

/// Default SQLx implementation of `SessionStore`.
///
/// Expects a table named `sessions` with columns:
///
/// ```text
/// id             TEXT PRIMARY KEY
/// user_id        TEXT NOT NULL
/// expires_at     TIMESTAMPTZ NOT NULL
/// invalidated_at TIMESTAMPTZ
/// created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
/// ```
#[derive(Debug, Clone, Default)]
pub struct SqlxSessionStore;

impl SqlxSessionStore {
    /// SQL to create the required table on SQLite.
    pub const SQLITE_SCHEMA: &'static str = r#"
        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            expires_at DATETIME NOT NULL,
            invalidated_at DATETIME,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
    "#;

    /// SQL to create the required table on Postgres.
    pub const POSTGRES_SCHEMA: &'static str = r#"
        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            expires_at TIMESTAMPTZ NOT NULL,
            invalidated_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );
    "#;
}

impl SessionStore for SqlxSessionStore {
    async fn create(
        &self,
        db: &Database,
        user_id: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<String, DbError> {
        let id = generate_session_id();

        match db {
            Database::Sqlite(pool) => {
                sqlx::query("INSERT INTO sessions (id, user_id, expires_at) VALUES (?, ?, ?)")
                    .bind(&id)
                    .bind(user_id)
                    .bind(expires_at)
                    .execute(pool)
                    .await?;
            }
            Database::Postgres(_pool) => {
                return Err(DbError::UnsupportedOperation);
            }
        }

        Ok(id)
    }

    async fn find_by_id(
        &self,
        db: &Database,
        session_id: &str,
    ) -> Result<Option<SessionRecord>, DbError> {
        match db {
            Database::Sqlite(pool) => {
                let row: Option<SessionRow> = sqlx::query_as(
                    "SELECT id, user_id, expires_at, invalidated_at FROM sessions WHERE id = ?",
                )
                .bind(session_id)
                .fetch_optional(pool)
                .await?;

                Ok(row.map(Into::into))
            }
            Database::Postgres(_pool) => Err(DbError::UnsupportedOperation),
        }
    }

    async fn invalidate(&self, db: &Database, session_id: &str) -> Result<(), DbError> {
        match db {
            Database::Sqlite(pool) => {
                sqlx::query("UPDATE sessions SET invalidated_at = CURRENT_TIMESTAMP WHERE id = ?")
                    .bind(session_id)
                    .execute(pool)
                    .await?;
            }
            Database::Postgres(_pool) => {
                return Err(DbError::UnsupportedOperation);
            }
        }

        Ok(())
    }

    async fn invalidate_all_for_user(&self, db: &Database, user_id: &str) -> Result<(), DbError> {
        match db {
            Database::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE sessions SET invalidated_at = CURRENT_TIMESTAMP WHERE user_id = ?",
                )
                .bind(user_id)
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

fn generate_session_id() -> String {
    let bytes: Vec<u8> = (0..32).map(|_| rand::random()).collect();
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: String,
    user_id: String,
    expires_at: DateTime<Utc>,
    invalidated_at: Option<DateTime<Utc>>,
}

impl From<SessionRow> for SessionRecord {
    fn from(row: SessionRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            expires_at: row.expires_at,
            invalidated_at: row.invalidated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::session::Session;

    #[derive(Debug, Clone)]
    struct TestUser {
        id: String,
        auth_version: i64,
    }

    impl AuthVersion for TestUser {
        fn auth_version(&self) -> i64 {
            self.auth_version
        }

        async fn increment_auth_version(&mut self, db: &Database) -> Result<(), DbError> {
            let Database::Sqlite(pool) = db else {
                return Err(DbError::UnsupportedOperation);
            };

            sqlx::query("UPDATE test_auth_users SET auth_version = auth_version + 1 WHERE id = ?")
                .bind(&self.id)
                .execute(pool)
                .await?;

            self.auth_version += 1;
            Ok(())
        }
    }

    async fn setup_db() -> (Database, TestUser) {
        let db = crate::testing::test_database().await.unwrap();
        let Database::Sqlite(pool) = &db else {
            panic!("expected sqlite");
        };

        sqlx::query(
            "CREATE TABLE test_auth_users (
                id TEXT PRIMARY KEY,
                auth_version INTEGER NOT NULL DEFAULT 1
            )",
        )
        .execute(pool)
        .await
        .unwrap();

        sqlx::query(SqlxSessionStore::SQLITE_SCHEMA)
            .execute(pool)
            .await
            .unwrap();

        sqlx::query("INSERT INTO test_auth_users (id, auth_version) VALUES ('u1', 1)")
            .execute(pool)
            .await
            .unwrap();

        (
            db,
            TestUser {
                id: "u1".to_string(),
                auth_version: 1,
            },
        )
    }

    #[tokio::test]
    async fn sign_out_all_invalidates_session_version() {
        let (db, mut user) = setup_db().await;
        let session = Session::default();

        crate::auth::sign_in(&session, "u1", 1);
        assert_eq!(crate::auth::session_auth_version(&session), Some(1));

        crate::auth::sign_out_all(&session, &db, &mut user)
            .await
            .unwrap();

        assert_eq!(user.auth_version, 2);
        assert_eq!(user.auth_version(), 2);
        assert!(crate::auth::current_user_id(&session).is_none());
        assert!(crate::auth::session_auth_version(&session).is_none());
    }

    #[tokio::test]
    async fn tracked_session_creation_and_invalidation() {
        let (db, _user) = setup_db().await;
        let store = SqlxSessionStore;
        let session = Session::default();

        let expires_at = Utc::now() + chrono::Duration::hours(1);
        sign_in_tracked(&session, &db, &store, "u1", 1, expires_at)
            .await
            .unwrap();

        let session_id = session.get("session_id").unwrap();
        let record = store.find_by_id(&db, &session_id).await.unwrap().unwrap();
        assert_eq!(record.user_id, "u1");
        assert!(record.invalidated_at.is_none());

        store.invalidate(&db, &session_id).await.unwrap();
        let invalidated = store.find_by_id(&db, &session_id).await.unwrap().unwrap();
        assert!(invalidated.invalidated_at.is_some());
    }

    #[tokio::test]
    async fn invalidate_all_for_user_invalidates_every_session() {
        let (db, _user) = setup_db().await;
        let store = SqlxSessionStore;
        let expires_at = Utc::now() + chrono::Duration::hours(1);
        let first = store.create(&db, "u1", expires_at).await.unwrap();
        let second = store.create(&db, "u1", expires_at).await.unwrap();

        store.invalidate_all_for_user(&db, "u1").await.unwrap();

        for id in [first, second] {
            let record = store.find_by_id(&db, &id).await.unwrap().unwrap();
            assert!(record.invalidated_at.is_some());
        }
    }

    #[tokio::test]
    async fn sqlite_store_rejects_postgres_database() {
        let db = Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let store = SqlxSessionStore;
        let expires_at = Utc::now();

        assert!(matches!(
            store.create(&db, "u1", expires_at).await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            store.find_by_id(&db, "id").await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            store.invalidate(&db, "id").await,
            Err(DbError::UnsupportedOperation)
        ));
        assert!(matches!(
            store.invalidate_all_for_user(&db, "u1").await,
            Err(DbError::UnsupportedOperation)
        ));

        let mut user = TestUser {
            id: "u1".to_string(),
            auth_version: 1,
        };
        assert!(matches!(
            user.increment_auth_version(&db).await,
            Err(DbError::UnsupportedOperation)
        ));
    }
}
