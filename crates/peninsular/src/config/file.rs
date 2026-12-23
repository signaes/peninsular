//! Raw configuration structures deserialized from TOML files.

use std::path::PathBuf;

/// Raw configuration as read from `Peninsular.toml`.
#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct ConfigFile {
    pub(crate) application: Option<ApplicationConfig>,
    pub(crate) server: Option<ServerConfig>,
    pub(crate) database: Option<DatabaseConfig>,
    pub(crate) views: Option<ViewsConfig>,
    pub(crate) sessions: Option<SessionsConfig>,
    pub(crate) jobs: Option<JobsConfig>,
    pub(crate) i18n: Option<I18nConfig>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct ApplicationConfig {
    pub(crate) name: Option<String>,
    pub(crate) env: Option<String>,
    pub(crate) default_per_page: Option<u32>,
    pub(crate) default_locale: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct ServerConfig {
    pub(crate) bind: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct DatabaseConfig {
    pub(crate) url: Option<String>,
    pub(crate) auto_migrate: Option<bool>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct ViewsConfig {
    pub(crate) root: Option<PathBuf>,
    pub(crate) default_layout: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct SessionsConfig {
    pub(crate) secret_key: Option<String>,
    pub(crate) cookie_name: Option<String>,
    pub(crate) secure_cookies: Option<bool>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct JobsConfig {
    pub(crate) database_url: Option<String>,
    pub(crate) queues: Option<Vec<String>>,
    pub(crate) concurrency: Option<u32>,
    pub(crate) poll_interval: Option<u64>,
    pub(crate) retry_delays: Option<Vec<u64>>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct I18nConfig {
    pub(crate) default_locale: Option<String>,
}
