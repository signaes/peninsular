//! CSRF token generation and validation.
//!
//! Peninsular supports the classic synchronizer-token pattern (token stored in
//! the session and rendered into forms) and an optional double-submit cookie
//! pattern (token echoed back in a non-HttpOnly cookie and sent by JavaScript
//! as a header or form field).

use axum::http::Method;

use crate::session::Session;

pub mod form;

pub use form::{CsrfForm, HasCsrfToken};

const SESSION_KEY: &str = "_csrf";

/// CSRF protection configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsrfConfig {
    /// Session key used to store the token.
    pub session_key: String,

    /// Cookie name used for the double-submit cookie.
    pub cookie_name: String,

    /// Whether to enable the double-submit cookie pattern.
    pub double_submit_cookie: bool,

    /// Recommended `SameSite` value for the double-submit cookie.
    pub same_site: SameSite,
}

impl Default for CsrfConfig {
    fn default() -> Self {
        Self {
            session_key: SESSION_KEY.to_string(),
            cookie_name: "csrf_token".to_string(),
            double_submit_cookie: false,
            same_site: SameSite::Strict,
        }
    }
}

/// `SameSite` policy for the double-submit cookie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    /// `SameSite=Strict`
    Strict,

    /// `SameSite=Lax`
    Lax,

    /// `SameSite=None` (requires `Secure`).
    None,
}

impl SameSite {
    /// Return the cookie `SameSite` attribute value.
    pub fn as_str(&self) -> &'static str {
        match self {
            SameSite::Strict => "Strict",
            SameSite::Lax => "Lax",
            SameSite::None => "None",
        }
    }
}

/// CSRF protector.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Csrf {
    config: CsrfConfig,
}

impl Csrf {
    /// Create a protector with the default configuration.
    pub fn new() -> Self {
        Self {
            config: CsrfConfig::default(),
        }
    }

    /// Create a protector with a custom configuration.
    pub fn with_config(config: CsrfConfig) -> Self {
        Self { config }
    }

    /// Return a reference to the configuration.
    pub fn config(&self) -> &CsrfConfig {
        &self.config
    }

    /// Return the configured cookie name for the double-submit cookie.
    pub fn cookie_name(&self) -> &str {
        &self.config.cookie_name
    }

    /// Return the configured session key.
    pub fn session_key(&self) -> &str {
        &self.config.session_key
    }

    /// Return the CSRF token stored in the session, generating one if absent.
    pub fn token(&self, session: &Session) -> String {
        if let Some(token) = session.get(&self.config.session_key) {
            return token;
        }

        let token = generate_token();
        session.set(&self.config.session_key, token.clone());

        token
    }

    /// Rotate the session token and return the new value.
    ///
    /// Useful after authentication events such as login, when the previous
    /// session should no longer be trusted for form submissions.
    pub fn rotate(&self, session: &Session) -> String {
        let token = generate_token();
        session.set(&self.config.session_key, token.clone());
        token
    }

    /// Return `true` if the HTTP method should never carry a CSRF token.
    ///
    /// Safe methods (`GET`, `HEAD`, `OPTIONS`, `TRACE`) are read-only and must
    /// not be used for state-changing actions. A token present on such a
    /// request is rejected by [`verify`](Self::verify).
    pub fn is_safe_method(&self, method: &Method) -> bool {
        matches!(
            method,
            &Method::GET | &Method::HEAD | &Method::OPTIONS | &Method::TRACE
        )
    }

    /// Verify a supplied token against the session.
    ///
    /// Returns `false` if the request method is safe (tokens are forbidden on
    /// read-only requests), if the session has no token, or if the supplied
    /// token does not match.
    pub fn verify(&self, session: &Session, supplied: &str, method: &Method) -> bool {
        if self.is_safe_method(method) {
            return false;
        }

        session
            .get(&self.config.session_key)
            .map(|expected| expected == supplied)
            .unwrap_or(false)
    }

    /// Verify a double-submit cookie value against a supplied token.
    ///
    /// Returns `false` if the request method is safe, if either value is
    /// missing, or if they do not match. When [`CsrfConfig::double_submit_cookie`]
    /// is enabled, this is the validation path for API/HTMX requests that send
    /// the cookie value back as a header or form field.
    pub fn verify_double_submit(
        &self,
        cookie_value: Option<&str>,
        supplied: Option<&str>,
        method: &Method,
    ) -> bool {
        if !self.config.double_submit_cookie || self.is_safe_method(method) {
            return false;
        }

        match (cookie_value, supplied) {
            (Some(expected), Some(value)) => expected == value && !expected.is_empty(),
            _ => false,
        }
    }

    /// Return the attributes recommended for the double-submit cookie.
    ///
    /// The cookie should be `Secure` in production, `SameSite=Strict` or `Lax`,
    /// and **not** `HttpOnly` so that JavaScript can read it.
    pub fn cookie_attributes(&self, secure: bool) -> String {
        let mut attrs = format!("SameSite={}", self.config.same_site.as_str());
        if secure || self.config.same_site == SameSite::None {
            attrs.push_str("; Secure");
        }
        attrs.push_str("; Path=/");
        attrs
    }
}

fn generate_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Legacy free-function API that uses the default session key.
///
/// Prefer [`Csrf::token`] for new code; this function is kept for backwards
/// compatibility with existing form helpers.
pub fn token(session: &Session) -> String {
    Csrf::new().token(session)
}

/// Legacy free-function API that uses the default session key.
///
/// Prefer [`Csrf::verify`]; this function does **not** reject safe methods.
pub fn verify(session: &Session, supplied: &str) -> bool {
    session
        .get(SESSION_KEY)
        .map(|expected| expected == supplied)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_generated_and_validated() {
        let csrf = Csrf::new();
        let session = Session::default();
        let token = csrf.token(&session);

        assert!(!token.is_empty());
        assert!(csrf.verify(&session, &token, &Method::POST));
        assert!(!csrf.verify(&session, "wrong-token", &Method::POST));
    }

    #[test]
    fn token_is_reused_when_present() {
        let csrf = Csrf::new();
        let session = Session::default();
        let first = csrf.token(&session);
        let second = csrf.token(&session);

        assert_eq!(first, second);
    }

    #[test]
    fn safe_methods_reject_tokens() {
        let csrf = Csrf::new();
        let session = Session::default();
        let token = csrf.token(&session);

        assert!(csrf.is_safe_method(&Method::GET));
        assert!(csrf.is_safe_method(&Method::HEAD));
        assert!(csrf.is_safe_method(&Method::OPTIONS));
        assert!(!csrf.verify(&session, &token, &Method::GET));
        assert!(!csrf.verify(&session, &token, &Method::HEAD));
        assert!(!csrf.verify(&session, &token, &Method::OPTIONS));
    }

    #[test]
    fn rotate_invalidation_previous_token() {
        let csrf = Csrf::new();
        let session = Session::default();
        let first = csrf.token(&session);
        let second = csrf.rotate(&session);

        assert_ne!(first, second);
        assert!(!csrf.verify(&session, &first, &Method::POST));
        assert!(csrf.verify(&session, &second, &Method::POST));
    }

    #[test]
    fn double_submit_cookie_verifies_matching_values() {
        let config = CsrfConfig {
            double_submit_cookie: true,
            ..Default::default()
        };
        let csrf = Csrf::with_config(config);

        assert!(csrf.verify_double_submit(Some("abc"), Some("abc"), &Method::POST));
        assert!(!csrf.verify_double_submit(Some("abc"), Some("def"), &Method::POST));
        assert!(!csrf.verify_double_submit(Some("abc"), None, &Method::POST));
    }

    #[test]
    fn double_submit_cookie_rejects_safe_methods() {
        let config = CsrfConfig {
            double_submit_cookie: true,
            ..Default::default()
        };
        let csrf = Csrf::with_config(config);

        assert!(!csrf.verify_double_submit(Some("abc"), Some("abc"), &Method::GET));
    }

    #[test]
    fn double_submit_cookie_disabled_by_default() {
        let csrf = Csrf::new();

        assert!(!csrf.verify_double_submit(Some("abc"), Some("abc"), &Method::POST));
    }

    #[test]
    fn cookie_attributes_include_samesite_and_path() {
        let csrf = Csrf::new();
        let attrs = csrf.cookie_attributes(false);

        assert!(attrs.contains("SameSite=Strict"));
        assert!(attrs.contains("Path=/"));
        assert!(!attrs.contains("Secure"));
    }

    #[test]
    fn cookie_attributes_force_secure_for_none() {
        let config = CsrfConfig {
            same_site: SameSite::None,
            ..Default::default()
        };
        let csrf = Csrf::with_config(config);
        let attrs = csrf.cookie_attributes(false);

        assert!(attrs.contains("SameSite=None"));
        assert!(attrs.contains("Secure"));
    }

    #[test]
    fn legacy_verify_matches_existing_token() {
        let session = Session::default();
        let token = token(&session);

        assert!(verify(&session, &token));
        assert!(!verify(&session, "wrong"));
    }

    #[test]
    fn custom_config_accessors_and_same_site_values() {
        let config = CsrfConfig {
            session_key: "_custom".to_string(),
            cookie_name: "custom_cookie".to_string(),
            double_submit_cookie: true,
            same_site: SameSite::Lax,
        };
        let csrf = Csrf::with_config(config.clone());
        let session = Session::default();

        assert_eq!(csrf.config(), &config);
        assert_eq!(csrf.cookie_name(), "custom_cookie");
        assert_eq!(csrf.session_key(), "_custom");
        assert_eq!(SameSite::Lax.as_str(), "Lax");
        assert_eq!(SameSite::None.as_str(), "None");
        assert!(csrf.cookie_attributes(true).contains("Secure"));
        assert!(!csrf.verify_double_submit(Some(""), Some(""), &Method::POST));
        assert!(csrf.verify_double_submit(Some("abc"), Some("abc"), &Method::POST));

        let token = csrf.token(&session);
        assert!(csrf.verify(&session, &token, &Method::POST));
        assert_eq!(session.get("_custom"), Some(token));
    }
}
