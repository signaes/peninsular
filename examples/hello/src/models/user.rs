//! User model with password reset and session invalidation support.

use peninsular::auth::{AuthVersion, PasswordResetUser};
use peninsular::db::{Database, DbError};

/// A user of the hello example app.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, peninsular::CrudModel)]
#[table = "users"]
pub struct User {
    /// Unique identifier.
    #[primary_key]
    pub id: i64,

    /// Email address, used for login and password reset.
    pub email: String,

    /// Bcrypt password hash.
    pub password_hash: String,

    /// Monotonic counter used to invalidate sessions via `sign_out_all`.
    pub auth_version: i64,
}

impl PasswordResetUser for User {
    type Id = i64;

    fn id(&self) -> &Self::Id {
        &self.id
    }

    async fn find_by_email(db: &Database, email: &str) -> Result<Option<Self>, DbError> {
        let Database::Sqlite(pool) = db else {
            return Err(DbError::UnsupportedOperation);
        };

        let row: Option<User> = sqlx::query_as("SELECT * FROM users WHERE email = ?")
            .bind(email)
            .fetch_optional(pool)
            .await?;

        Ok(row)
    }

    async fn find_by_id(db: &Database, id: Self::Id) -> Result<Option<Self>, DbError> {
        let Database::Sqlite(pool) = db else {
            return Err(DbError::UnsupportedOperation);
        };

        let row: Option<User> = sqlx::query_as("SELECT * FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?;

        Ok(row)
    }

    async fn update_password_hash(&mut self, db: &Database, hash: &str) -> Result<(), DbError> {
        let Database::Sqlite(pool) = db else {
            return Err(DbError::UnsupportedOperation);
        };

        sqlx::query(
            "UPDATE users SET password_hash = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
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

impl AuthVersion for User {
    fn auth_version(&self) -> i64 {
        self.auth_version
    }

    async fn increment_auth_version(&mut self, db: &Database) -> Result<(), DbError> {
        let Database::Sqlite(pool) = db else {
            return Err(DbError::UnsupportedOperation);
        };

        sqlx::query(
            "UPDATE users SET auth_version = auth_version + 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(self.id)
        .execute(pool)
        .await?;

        self.auth_version += 1;
        Ok(())
    }
}

/// Hash a plaintext password with bcrypt.
pub fn hash_password(password: &str) -> Result<String, bcrypt::BcryptError> {
    bcrypt::hash(password, bcrypt::DEFAULT_COST)
}

/// Verify a plaintext password against a bcrypt hash.
pub fn verify_password(password: &str, hash: &str) -> Result<bool, bcrypt::BcryptError> {
    bcrypt::verify(password, hash)
}
