//! Internal helpers for loading and merging configuration sources.

use std::path::{Path, PathBuf};

use std::time::Duration;

use crate::config::file::ConfigFile;
use crate::config::{Config, ConfigError, Environment};
use crate::jobs::QueueConfig;

pub(crate) fn detect_environment(file: &ConfigFile) -> Environment {
    std::env::var("PENINSULAR_ENV")
        .or_else(|_| std::env::var("APP_ENV"))
        .ok()
        .and_then(|name| Environment::from_name(&name))
        .or_else(|| {
            file.application
                .as_ref()
                .and_then(|app| app.env.as_ref())
                .and_then(|name| Environment::from_name(name))
        })
        .unwrap_or(Environment::Development)
}

pub(crate) fn read_config_file(root: &Path) -> Result<ConfigFile, ConfigError> {
    let path = root.join("Peninsular.toml");

    if !path.exists() {
        return Ok(ConfigFile::default());
    }

    let source = std::fs::read_to_string(&path)?;

    Ok(toml::from_str(&source)?)
}

pub(crate) fn read_env_config_file(
    root: &Path,
    env: Environment,
) -> Result<ConfigFile, ConfigError> {
    let path = root.join("config").join(format!("{}.toml", env.name()));

    if !path.exists() {
        return Ok(ConfigFile::default());
    }

    let source = std::fs::read_to_string(&path)?;

    Ok(toml::from_str(&source)?)
}

pub(crate) fn merge_configs(base: ConfigFile, override_: ConfigFile) -> ConfigFile {
    ConfigFile {
        application: merge_optional(base.application, override_.application),
        server: merge_optional(base.server, override_.server),
        database: merge_optional(base.database, override_.database),
        views: merge_optional(base.views, override_.views),
        sessions: merge_optional(base.sessions, override_.sessions),
        jobs: merge_optional(base.jobs, override_.jobs),
        i18n: merge_optional(base.i18n, override_.i18n),
    }
}

fn merge_optional<T>(base: Option<T>, override_: Option<T>) -> Option<T> {
    override_.or(base)
}

pub(crate) fn apply_defaults(file: ConfigFile, env: Environment, root: &Path) -> Config {
    let app = file.application.unwrap_or_default();
    let server = file.server.unwrap_or_default();
    let database = file.database.unwrap_or_default();
    let views = file.views.unwrap_or_default();
    let sessions = file.sessions.unwrap_or_default();
    let jobs = file.jobs.unwrap_or_default();
    let i18n = file.i18n.unwrap_or_default();

    let views_root = views
        .root
        .map(|path| resolve_path(root, &path))
        .unwrap_or_else(|| root.join("app/views"));

    let mut queue_config = QueueConfig::default();
    if let Some(queues) = jobs.queues {
        queue_config.queues = queues;
    }
    if let Some(concurrency) = jobs.concurrency {
        queue_config.concurrency = concurrency.max(1) as usize;
    }
    if let Some(poll_interval) = jobs.poll_interval {
        queue_config.poll_interval = Duration::from_secs(poll_interval.max(1));
    }
    if let Some(retry_delays) = jobs.retry_delays {
        queue_config.retry_delays = retry_delays.into_iter().map(Duration::from_secs).collect();
    }

    let database_url = database
        .url
        .unwrap_or_else(|| "sqlite:./db/development.db".to_string());
    let jobs_database_url = jobs
        .database_url
        .unwrap_or_else(|| derive_jobs_database_url(&database_url));

    Config {
        name: app.name.unwrap_or_else(|| "peninsular_app".to_string()),
        env,
        bind: server.bind.unwrap_or_else(|| "127.0.0.1:3000".to_string()),
        database_url,
        jobs_database_url,
        auto_migrate: database.auto_migrate.unwrap_or(true),
        project_root: root.to_path_buf(),
        views_root,
        default_layout: views
            .default_layout
            .unwrap_or_else(|| "application".to_string()),
        secret_key: sessions
            .secret_key
            .unwrap_or_else(|| "change-me-in-production".to_string()),
        cookie_name: sessions
            .cookie_name
            .unwrap_or_else(|| "peninsular_session".to_string()),
        secure_cookies: sessions
            .secure_cookies
            .unwrap_or(env == Environment::Production),
        default_per_page: app.default_per_page.unwrap_or(25).max(1),
        default_locale: i18n
            .default_locale
            .or(app.default_locale)
            .unwrap_or_else(|| "en".to_string()),
        jobs: queue_config,
    }
}

/// Derive a default job-queue database URL from the main application URL.
///
/// For SQLite URLs ending in `.db`, appends `_jobs` before the extension so
/// `sqlite:./db/development.db` becomes `sqlite:./db/development_jobs.db`.
/// For all other URLs the input is returned unchanged; apps using non-SQLite
/// drivers should set `[jobs].database_url` explicitly.
fn derive_jobs_database_url(database_url: &str) -> String {
    if let Some(prefix) = database_url.strip_suffix(".db") {
        format!("{prefix}_jobs.db")
    } else {
        database_url.to_string()
    }
}

fn resolve_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

pub(crate) fn apply_env_overrides(config: &mut Config) -> Result<(), ConfigError> {
    if let Ok(url) = std::env::var("PENINSULAR_DATABASE_URL") {
        config.database_url = url;
    }

    if let Ok(url) = std::env::var("PENINSULAR_JOBS_DATABASE_URL") {
        config.jobs_database_url = url;
    }

    if let Ok(bind) = std::env::var("PENINSULAR_BIND") {
        config.bind = bind;
    }

    if let Ok(secret) = std::env::var("PENINSULAR_SECRET_KEY") {
        config.secret_key = secret;
    }

    if let Ok(name) = std::env::var("PENINSULAR_COOKIE_NAME") {
        config.cookie_name = name;
    }

    if let Ok(value) = std::env::var("PENINSULAR_SECURE_COOKIES") {
        config.secure_cookies = value
            .parse::<bool>()
            .map_err(|_| ConfigError::InvalidEnvVar {
                name: "PENINSULAR_SECURE_COOKIES",
                value,
            })?;
    }

    if let Ok(value) = std::env::var("PENINSULAR_DEFAULT_PER_PAGE") {
        let per_page = value
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| ConfigError::InvalidEnvVar {
                name: "PENINSULAR_DEFAULT_PER_PAGE",
                value: value.clone(),
            })?;
        config.default_per_page = per_page;
    }

    Ok(())
}
