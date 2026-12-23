//! Cookie-based sessions and flash messages.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use cookie::{Cookie, CookieJar, Key, SameSite};
use sha2::{Digest, Sha256};
use tower_cookies::{Cookie as TowerCookie, Cookies};

use crate::app::AppState;

pub(crate) const SESSION_COOKIE: &str = "peninsular_session";
const FLASH_KEY: &str = "_flash";

fn derive_key(secret: &str) -> Key {
    let hash = Sha256::digest(secret.as_bytes());
    Key::derive_from(&hash)
}

/// A session-backed bag of string values stored in a signed cookie.
#[derive(Debug, Clone, Default)]
pub struct Session {
    inner: Arc<RwLock<SessionInner>>,
}

#[derive(Debug, Default)]
struct SessionInner {
    data: BTreeMap<String, String>,
    changed: bool,
}

impl Session {
    /// Return the value for a key, if present.
    pub fn get(&self, key: &str) -> Option<String> {
        let inner = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.data.get(key).cloned()
    }

    /// Store a value under a key.
    pub fn set(&self, key: &str, value: String) {
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.data.insert(key.to_string(), value);
        inner.changed = true;
    }

    /// Remove a key.
    pub fn remove(&self, key: &str) {
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.data.remove(key);
        inner.changed = true;
    }

    /// Add a flash message.
    pub fn flash(&self, message: impl Into<String>) {
        self.set(FLASH_KEY, message.into());
    }

    /// Read and clear the flash message.
    pub fn take_flash(&self) -> Option<String> {
        let message = self.get(FLASH_KEY);
        if message.is_some() {
            self.remove(FLASH_KEY);
        }
        message
    }

    /// Return true if the session has been mutated.
    fn is_changed(&self) -> bool {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .changed
    }

    /// Serialize and sign the session data into a cookie value.
    pub(crate) fn sign(&self, secret: &str) -> Option<String> {
        let inner = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let value = serde_json::to_string(&inner.data).ok()?;
        let key = derive_key(secret);
        let mut jar = CookieJar::new();
        let mut cookie = Cookie::new(SESSION_COOKIE, value);
        cookie.set_same_site(SameSite::Lax);
        cookie.set_http_only(true);
        cookie.set_path("/");
        jar.signed_mut(&key).add(cookie);
        jar.get(SESSION_COOKIE).map(|c| c.value().to_string())
    }

    /// Load a session from a signed cookie value.
    pub(crate) fn load(secret: &str, raw_value: &str) -> Option<Self> {
        let key = derive_key(secret);
        let mut jar = CookieJar::new();
        let cookie = Cookie::new(SESSION_COOKIE, raw_value.to_string());
        jar.add(cookie);
        let verified = jar.signed(&key).get(SESSION_COOKIE)?;
        let data: BTreeMap<String, String> = serde_json::from_str(verified.value()).ok()?;
        Some(Self {
            inner: Arc::new(RwLock::new(SessionInner {
                data,
                changed: false,
            })),
        })
    }
}

/// Axum middleware that loads the session from a signed cookie before the
/// request and persists it back to the response afterwards.
pub async fn session_layer(
    State(state): State<AppState>,
    cookies: Cookies,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let raw_value = cookies.get(SESSION_COOKIE).map(|c| c.value().to_string());
    let session = raw_value
        .and_then(|value| Session::load(&state.config.secret_key, &value))
        .unwrap_or_default();

    request.extensions_mut().insert(session.clone());
    let response = next.run(request).await;

    if session.is_changed()
        && let Some(signed) = session.sign(&state.config.secret_key)
    {
        let mut cookie = TowerCookie::new(SESSION_COOKIE, signed);
        cookie.set_same_site(tower_cookies::cookie::SameSite::Lax);
        cookie.set_http_only(true);
        cookie.set_secure(state.config.secure_cookies);
        cookie.set_path("/");
        cookies.add(cookie);
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_session_data() {
        let session = Session::default();
        session.set("user_id", "42".to_string());
        session.flash("Saved successfully");

        let signed = session.sign("secret-key").unwrap();
        let loaded = Session::load("secret-key", &signed).unwrap();

        assert_eq!(loaded.get("user_id"), Some("42".to_string()));
        assert_eq!(loaded.take_flash(), Some("Saved successfully".to_string()));
        assert!(loaded.get(FLASH_KEY).is_none());
    }

    #[test]
    fn tampered_session_is_rejected() {
        let session = Session::default();
        session.set("user_id", "42".to_string());
        let signed = session.sign("secret-key").unwrap();
        let tampered = format!("{signed}-extra");

        assert!(Session::load("secret-key", &tampered).is_none());
    }

    #[test]
    fn signing_is_deterministic_regardless_of_insertion_order() {
        let first = Session::default();
        first.set("user_id", "42".to_string());
        first.set("auth_version", "3".to_string());

        let second = Session::default();
        second.set("auth_version", "3".to_string());
        second.set("user_id", "42".to_string());

        assert_eq!(
            first.sign("secret-key"),
            second.sign("secret-key"),
            "same session data must produce byte-identical cookies"
        );
    }

    #[test]
    fn poisoned_lock_is_recovered_without_dropping_updates() {
        let session = Session::default();
        let poisoned = session.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = poisoned.inner.write().unwrap();
            panic!("poison session lock");
        }));
        assert!(result.is_err());

        session.set("user_id", "42".to_string());
        assert_eq!(session.get("user_id"), Some("42".to_string()));
        assert!(session.is_changed());

        session.remove("user_id");
        assert!(session.get("user_id").is_none());
    }
}
