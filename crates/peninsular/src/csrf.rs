//! CSRF token generation and validation.

use crate::session::Session;

const CSRF_KEY: &str = "_csrf";

/// Return the CSRF token stored in the session, generating one if absent.
pub fn token(session: &Session) -> String {
    if let Some(token) = session.get(CSRF_KEY) {
        return token;
    }

    let token = uuid::Uuid::new_v4().to_string();
    session.set(CSRF_KEY, token.clone());

    token
}

/// Validate a supplied token against the session.
pub fn verify(session: &Session, supplied: &str) -> bool {
    session
        .get(CSRF_KEY)
        .map(|expected| expected == supplied)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_generated_and_validated() {
        let session = Session::default();
        let token = token(&session);

        assert!(!token.is_empty());
        assert!(verify(&session, &token));
        assert!(!verify(&session, "wrong-token"));
    }

    #[test]
    fn token_is_reused_when_present() {
        let session = Session::default();
        let first = token(&session);
        let second = token(&session);

        assert_eq!(first, second);
    }
}
