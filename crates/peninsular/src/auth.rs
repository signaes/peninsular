//! Authentication scaffold.

use std::future::Future;
use std::str::FromStr;

use crate::db::Database;
use crate::session::Session;

/// A type that can be authenticated from a session user id.
pub trait Authenticate: Sized + Send + Sync + 'static {
    /// The type used to identify the user in the session.
    type Id: Send + Sync + Clone + FromStr + ToString + 'static;

    /// Look up a user by id.
    fn find_by_id(
        db: &Database,
        id: Self::Id,
    ) -> impl Future<Output = Result<Option<Self>, crate::db::DbError>> + Send;
}

/// Sign a user id into the session.
pub fn sign_in(session: &Session, user_id: impl ToString) {
    session.set("user_id", user_id.to_string());
}

/// Sign the current user out of the session.
pub fn sign_out(session: &Session) {
    session.remove("user_id");
}

/// Return the signed-in user's id, if any.
pub fn current_user_id(session: &Session) -> Option<String> {
    session.get("user_id")
}

/// Load the currently authenticated user, if any.
pub fn current_user<User: Authenticate>(
    db: &Database,
    session: &Session,
) -> impl Future<Output = Result<Option<User>, crate::db::DbError>> + Send {
    let id = current_user_id(session).and_then(|raw| raw.parse::<User::Id>().ok());

    async move {
        match id {
            Some(id) => User::find_by_id(db, id).await,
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

        sign_in(&session, 42i64);
        assert_eq!(current_user_id(&session), Some("42".to_string()));

        sign_out(&session);
        assert!(current_user_id(&session).is_none());
    }
}
