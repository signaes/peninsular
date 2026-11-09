//! Authentication scaffold with password reset, session invalidation, and rate
//! limiting.

use std::future::Future;
use std::str::FromStr;

use crate::db::{Database, DbError};
use crate::session::Session;

pub mod password_reset;
pub mod rate_limit;
pub mod session;

pub use password_reset::{
    PasswordResetUser, ResetToken, ResetTokenRecord, ResetTokenStore, SqlxResetTokenStore,
    request_reset, reset_password,
};
pub use rate_limit::{
    MemoryRateLimiter, RateLimitError, RateLimiter, check_login_attempt, check_password_reset,
};
pub use session::{AuthVersion, SessionStore, SqlxSessionStore};

/// A type that can be authenticated from a session user id.
pub trait Authenticate: Sized + Send + Sync + 'static {
    /// The type used to identify the user in the session.
    type Id: Send + Sync + Clone + FromStr + ToString + 'static;

    /// Look up a user by id.
    fn find_by_id(
        db: &Database,
        id: Self::Id,
    ) -> impl Future<Output = Result<Option<Self>, DbError>> + Send;
}

/// Sign a user id into the session.
///
/// Stores both the user id and the user's current auth version so that
/// `sign_out_all` can invalidate this session later. The CSRF token is also
/// rotated to prevent fixation attacks on the login flow.
pub fn sign_in(session: &Session, user_id: impl ToString, auth_version: i64) {
    session.set("user_id", user_id.to_string());
    session.set("auth_version", auth_version.to_string());
    crate::csrf::Csrf::new().rotate(session);
}

/// Sign the current user out of the session.
pub fn sign_out(session: &Session) {
    session.remove("user_id");
    session.remove("auth_version");
    session.remove("session_id");
}

/// Sign the user out of all sessions by incrementing their auth version.
///
/// Existing sessions that store the old version will be rejected by
/// `current_user` until they sign in again.
pub async fn sign_out_all<User: AuthVersion>(
    session: &Session,
    db: &Database,
    user: &mut User,
) -> Result<(), DbError> {
    user.increment_auth_version(db).await?;
    sign_out(session);
    Ok(())
}

/// Return the signed-in user's id, if any.
pub fn current_user_id(session: &Session) -> Option<String> {
    session.get("user_id")
}

/// Return the auth version stored in the session, if any.
pub fn session_auth_version(session: &Session) -> Option<i64> {
    session
        .get("auth_version")
        .and_then(|raw| raw.parse::<i64>().ok())
}

/// Load the currently authenticated user, if any, verifying the session's auth
/// version matches the user's current version.
pub fn current_user<User: Authenticate + AuthVersion>(
    db: &Database,
    session: &Session,
) -> impl Future<Output = Result<Option<User>, DbError>> + Send {
    let id = current_user_id(session).and_then(|raw| raw.parse::<User::Id>().ok());
    let session_version = session_auth_version(session);

    async move {
        match id {
            Some(id) => match User::find_by_id(db, id).await? {
                Some(user) => {
                    if session_version == Some(user.auth_version()) {
                        Ok(Some(user))
                    } else {
                        Ok(None)
                    }
                }
                None => Ok(None),
            },
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_and_out() {
        let session = Session::default();

        assert!(current_user_id(&session).is_none());

        sign_in(&session, 42i64, 1);
        assert_eq!(current_user_id(&session), Some("42".to_string()));
        assert_eq!(session_auth_version(&session), Some(1));

        sign_out(&session);
        assert!(current_user_id(&session).is_none());
        assert!(session_auth_version(&session).is_none());
    }

    #[test]
    fn session_auth_version_parses_only_valid_values() {
        let session = Session::default();
        assert!(session_auth_version(&session).is_none());

        session.set("auth_version", "not-a-number".to_string());
        assert!(session_auth_version(&session).is_none());

        session.set("auth_version", "7".to_string());
        assert_eq!(session_auth_version(&session), Some(7));
    }
}
