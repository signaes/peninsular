//! Shared application state.

use std::sync::Arc;

use crate::auth::MemoryRateLimiter;
use crate::db::Database;
use crate::i18n::I18n;
use crate::view::View;

/// Shared application state passed to every handler.
#[derive(Clone)]
pub struct AppState {
    /// Application configuration.
    pub config: Arc<crate::config::Config>,

    /// Application database handle.
    pub db: Database,

    /// Background job queue database handle.
    pub jobs_db: Database,

    /// View engine.
    pub view: View,

    /// Loaded locale catalogs.
    pub i18n: Arc<I18n>,

    /// Default in-memory rate limiter for authentication endpoints.
    pub rate_limiter: Arc<MemoryRateLimiter>,
}
