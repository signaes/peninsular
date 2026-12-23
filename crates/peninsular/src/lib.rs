//! Peninsular — a personal, Rails/Django-inspired web framework for Rust.
//!
//! Built on Axum, SQLx, SQLite/Postgres, and the `insular` HTML component
//! library. See `ARCHITECTURE.md` for design decisions.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
// Unit tests assert outcomes with unwrap; production code must handle errors.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

// Allow the proc macros to refer to this crate as `peninsular` from within
// the crate itself.
#[cfg(test)]
extern crate self as peninsular;

pub mod app;
pub mod auth;
pub mod config;
pub mod controller;
pub mod csrf;
pub mod db;
pub mod email;
pub mod error;
pub mod i18n;
pub mod jobs;
pub mod model;
pub mod repository;
pub mod session;
pub mod testing;
pub mod validation;
pub mod view;

pub use app::{AppState, Application, ControllerContext};
pub use auth::{
    AuthVersion, Authenticate, MemoryRateLimiter, PasswordResetUser, RateLimiter, ResetToken,
    ResetTokenRecord, ResetTokenStore, SessionStore, SqlxResetTokenStore, SqlxSessionStore,
    check_login_attempt, check_password_reset, current_user, current_user_id, request_reset,
    reset_password, sign_in, sign_out, sign_out_all,
};
pub use config::{Config, ConfigError, Environment};
pub use controller::Controller;
pub use csrf::{Csrf, CsrfConfig, CsrfForm, HasCsrfToken, SameSite, token, verify};
pub use db::{Database, DbError, Dialect};
pub use email::{
    Email, EmailError, EmailSender, FileEmailSender, NullEmailSender, StdoutEmailSender,
};
pub use error::Error;
pub use i18n::{Catalog, I18n, I18nError};
pub use jobs::{Job, JobError, JobRegistry, Perform, QueueConfig, WorkerPool};
pub use model::{Model, ModelError};
pub use peninsular_macros::{CrudModel, embed_views};
pub use repository::{
    Direction, Filter, FilterValue, Paginated, Pagination, Query, Repository, SqlxModel,
    SqlxRepository, SqlxTransaction,
};
pub use session::Session;
pub use testing::TestApp;
pub use validation::{Validate, Validation, ValidationError};
pub use view::{View, ViewError};
