//! Application configuration for Peninsular.

use std::path::{Path, PathBuf};

mod file;
mod loader;

/// Deployment environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Environment {
    /// Development environment.
    #[default]
    Development,

    /// Test environment.
    Test,

    /// Production environment.
    Production,
}

impl Environment {
    /// Parse an environment from its lowercase name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "development" => Some(Self::Development),
            "test" => Some(Self::Test),
            "production" => Some(Self::Production),
            _ => None,
        }
    }

    /// Return the lowercase name of this environment.
    pub fn name(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Production => "production",
        }
    }
}

/// Loaded Peninsular application configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Application name.
    pub name: String,

    /// Runtime environment.
    pub env: Environment,

    /// Server bind address.
    pub bind: String,

    /// Database URL.
    pub database_url: String,

    /// Background job queue database URL.
    pub jobs_database_url: String,

    /// Whether to run migrations automatically on boot in development.
    pub auto_migrate: bool,

    /// Project root directory (where `Peninsular.toml` lives).
    pub project_root: PathBuf,

    /// Root directory for views.
    pub views_root: PathBuf,

    /// Default layout name.
    pub default_layout: String,

    /// Session secret key.
    pub secret_key: String,

    /// Session cookie name.
    pub cookie_name: String,

    /// Whether to mark the session cookie as `Secure` (HTTPS only).
    pub secure_cookies: bool,

    /// Default number of records per page when paginating results.
    pub default_per_page: u32,

    /// Default locale for translations.
    pub default_locale: String,

    /// Background job worker-pool configuration.
    pub jobs: crate::jobs::QueueConfig,
}

/// Errors that can occur while loading configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// I/O error reading a config file.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// TOML parse error.
    #[error("toml parse error: {0}")]
    Toml(#[from] toml::de::Error),

    /// An environment override has an invalid value.
    #[error("invalid value for {name}: {value:?}")]
    InvalidEnvVar {
        /// Environment variable name.
        name: &'static str,

        /// Rejected value.
        value: String,
    },
}

impl Config {
    /// Load configuration from `Peninsular.toml` in the current directory,
    /// applying environment-specific overrides and `.env` variables.
    pub fn load() -> Result<Self, ConfigError> {
        let root = std::env::current_dir()?;
        Self::load_from(root)
    }

    /// Load configuration from the given root directory.
    pub fn load_from(root: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let root = root.as_ref();

        let _ = dotenvy::from_filename(root.join(".env"));
        let _ = dotenvy::dotenv();

        Self::load_from_with_env(root, &loader::ProcessEnv)
    }

    /// Load configuration using an explicit environment source.
    ///
    /// Reads `Peninsular.toml` and the environment-specific override file under
    /// `root`, applying defaults and environment overrides from `vars` without
    /// touching process environment variables or `.env` files.
    pub(crate) fn load_from_with_env(
        root: &Path,
        vars: &dyn loader::EnvSource,
    ) -> Result<Self, ConfigError> {
        let file = loader::read_config_file(root)?;
        let env = loader::detect_environment(&file, vars);
        let override_file = loader::read_env_config_file(root, env)?;

        let merged = loader::merge_configs(file, override_file);
        let mut config = loader::apply_defaults(merged, env, root);
        loader::apply_env_overrides(&mut config, vars)?;

        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serial_test::serial;

    use super::*;

    fn write(root: &Path, path: &str, content: &str) {
        let path = root.join(path);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }

        std::fs::write(&path, content).unwrap();
    }

    #[test]
    #[serial]
    fn load_uses_defaults_when_no_config_file_exists() {
        let root = tempfile::tempdir().unwrap();
        let config = Config::load_from(root.path()).unwrap();

        assert_eq!(config.name, "peninsular_app");
        assert_eq!(config.env, Environment::Development);
        assert_eq!(config.bind, "127.0.0.1:3000");
        assert!(config.database_url.starts_with("sqlite:"));
        assert!(config.jobs_database_url.contains("_jobs.db"));
        assert!(config.auto_migrate);
        assert_eq!(config.default_layout, "application");
        assert!(!config.secret_key.is_empty());
        assert_eq!(config.default_per_page, 25);
        assert_eq!(config.default_locale, "en");
        assert!(!config.secure_cookies);
    }

    #[test]
    #[serial]
    fn secure_cookies_default_to_production_and_can_be_overridden() {
        let production = tempfile::tempdir().unwrap();
        write(
            production.path(),
            "Peninsular.toml",
            r#"
[application]
env = "production"
"#,
        );
        assert!(Config::load_from(production.path()).unwrap().secure_cookies);

        let development = tempfile::tempdir().unwrap();
        write(
            development.path(),
            "Peninsular.toml",
            r#"
[application]
env = "development"

[sessions]
secure_cookies = true
"#,
        );
        assert!(
            Config::load_from(development.path())
                .unwrap()
                .secure_cookies
        );

        let disabled = tempfile::tempdir().unwrap();
        write(
            disabled.path(),
            "Peninsular.toml",
            r#"
[application]
env = "production"

[sessions]
secure_cookies = false
"#,
        );
        assert!(!Config::load_from(disabled.path()).unwrap().secure_cookies);
    }

    #[test]
    #[serial]
    fn load_reads_peninsular_toml() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[application]
name = "blog"
default_per_page = 10

[server]
bind = "0.0.0.0:8080"

[database]
url = "sqlite:./blog.db"
auto_migrate = false

[views]
root = "views"
default_layout = "site"

[sessions]
secret_key = "super-secret"
cookie_name = "blog_session"
"#,
        );

        let config = Config::load_from(root.path()).unwrap();

        assert_eq!(config.name, "blog");
        assert_eq!(config.bind, "0.0.0.0:8080");
        assert_eq!(config.database_url, "sqlite:./blog.db");
        assert!(!config.auto_migrate);
        assert_eq!(config.views_root, root.path().join("views"));
        assert_eq!(config.default_layout, "site");
        assert_eq!(config.secret_key, "super-secret");
        assert_eq!(config.cookie_name, "blog_session");
        assert_eq!(config.default_per_page, 10);
        assert_eq!(config.default_locale, "en");
    }

    #[test]
    #[serial]
    fn load_derives_jobs_database_url_from_app_database_url() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[database]
url = "sqlite:./db/app.db"
"#,
        );

        let config = Config::load_from(root.path()).unwrap();

        assert_eq!(config.database_url, "sqlite:./db/app.db");
        assert_eq!(config.jobs_database_url, "sqlite:./db/app_jobs.db");
    }

    #[test]
    #[serial]
    fn load_uses_explicit_jobs_database_url() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[jobs]
database_url = "sqlite:./db/custom_jobs.db"
"#,
        );

        let config = Config::load_from(root.path()).unwrap();

        assert_eq!(config.jobs_database_url, "sqlite:./db/custom_jobs.db");
    }

    fn env_map(entries: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        entries
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn load_applies_environment_specific_override() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[application]
name = "blog"

[database]
url = "sqlite:./dev.db"
"#,
        );

        write(
            root.path(),
            "config/test.toml",
            r#"
[database]
url = "sqlite:./test.db"
"#,
        );

        let config =
            Config::load_from_with_env(root.path(), &env_map(&[("PENINSULAR_ENV", "test")]))
                .unwrap();

        assert_eq!(config.env, Environment::Test);
        assert_eq!(config.database_url, "sqlite:./test.db");
        assert_eq!(config.name, "blog");
    }

    #[test]
    fn load_applies_env_var_overrides() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[database]
url = "sqlite:./dev.db"
"#,
        );

        let vars = env_map(&[
            ("PENINSULAR_DATABASE_URL", "postgres://localhost/app"),
            ("PENINSULAR_JOBS_DATABASE_URL", "postgres://localhost/jobs"),
            ("PENINSULAR_BIND", "127.0.0.1:9000"),
            ("PENINSULAR_SECRET_KEY", "from-env"),
            ("PENINSULAR_COOKIE_NAME", "from_env_cookie"),
            ("PENINSULAR_DEFAULT_PER_PAGE", "50"),
        ]);
        let config = Config::load_from_with_env(root.path(), &vars).unwrap();

        assert_eq!(config.database_url, "postgres://localhost/app");
        assert_eq!(config.jobs_database_url, "postgres://localhost/jobs");
        assert_eq!(config.bind, "127.0.0.1:9000");
        assert_eq!(config.secret_key, "from-env");
        assert_eq!(config.cookie_name, "from_env_cookie");
        assert_eq!(config.default_per_page, 50);
    }

    #[test]
    #[serial]
    fn load_reads_from_current_directory() {
        let original = std::env::current_dir().unwrap();
        let root = tempfile::tempdir().unwrap();
        write(
            root.path(),
            "Peninsular.toml",
            "[application]\nname = \"cwd_app\"\n",
        );
        std::env::set_current_dir(root.path()).unwrap();
        let result = Config::load();
        std::env::set_current_dir(original).unwrap();

        assert_eq!(result.unwrap().name, "cwd_app");
    }

    #[test]
    #[serial]
    fn load_reads_i18n_default_locale() {
        let root = tempfile::tempdir().unwrap();

        write(
            root.path(),
            "Peninsular.toml",
            r#"
[i18n]
default_locale = "pt-BR"
"#,
        );

        let config = Config::load_from(root.path()).unwrap();
        assert_eq!(config.default_locale, "pt-BR");
    }

    #[test]
    fn load_rejects_invalid_default_per_page_override() {
        let root = tempfile::tempdir().unwrap();

        for value in ["0", "not-a-number"] {
            let err = Config::load_from_with_env(
                root.path(),
                &env_map(&[("PENINSULAR_DEFAULT_PER_PAGE", value)]),
            )
            .unwrap_err();

            assert!(matches!(
                err,
                ConfigError::InvalidEnvVar {
                    name: "PENINSULAR_DEFAULT_PER_PAGE",
                    ..
                }
            ));
        }
    }

    #[test]
    fn environment_names_and_parsing() {
        assert_eq!(
            Environment::from_name("PRODUCTION"),
            Some(Environment::Production)
        );
        assert_eq!(Environment::from_name("unknown"), None);
        assert_eq!(Environment::Development.name(), "development");
        assert_eq!(Environment::Test.name(), "test");
        assert_eq!(Environment::Production.name(), "production");
    }

    #[test]
    #[serial]
    fn load_keeps_non_sqlite_jobs_url_and_absolute_views_root() {
        let root = tempfile::tempdir().unwrap();
        let views = root.path().join("custom_views");
        write(
            root.path(),
            "Peninsular.toml",
            &format!(
                r#"
[database]
url = "postgres://localhost/app"

[views]
root = "{}"
"#,
                views.display()
            ),
        );

        let config = Config::load_from(root.path()).unwrap();

        assert_eq!(config.jobs_database_url, "postgres://localhost/app");
        assert_eq!(config.views_root, views);
    }

    #[test]
    #[serial]
    fn load_returns_error_for_malformed_toml() {
        let root = tempfile::tempdir().unwrap();

        write(root.path(), "Peninsular.toml", "this is not valid toml = {");

        let result = Config::load_from(root.path());

        assert!(result.is_err());
    }
}
