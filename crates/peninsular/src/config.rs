//! Application configuration for Peninsular.

use std::path::{Path, PathBuf};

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

/// Raw configuration as read from `Peninsular.toml`.
#[derive(Debug, Default, serde::Deserialize)]
struct ConfigFile {
    application: Option<ApplicationConfig>,
    server: Option<ServerConfig>,
    database: Option<DatabaseConfig>,
    views: Option<ViewsConfig>,
    sessions: Option<SessionsConfig>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct ApplicationConfig {
    name: Option<String>,
    env: Option<String>,
    default_per_page: Option<u32>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct ServerConfig {
    bind: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct DatabaseConfig {
    url: Option<String>,
    auto_migrate: Option<bool>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct ViewsConfig {
    root: Option<PathBuf>,
    default_layout: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct SessionsConfig {
    secret_key: Option<String>,
    cookie_name: Option<String>,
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

    /// Default number of records per page when paginating results.
    pub default_per_page: u32,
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
}

impl Config {
    /// Load configuration from `Peninsular.toml` in the current directory,
    /// applying environment-specific overrides and `.env` variables.
    pub fn load() -> Result<Self, ConfigError> {
        Self::load_from(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    /// Load configuration from the given root directory.
    pub fn load_from(root: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let root = root.as_ref();

        let _ = dotenvy::from_filename(root.join(".env"));
        let _ = dotenvy::dotenv();

        let file = Self::read_config_file(root)?;
        let env = Self::detect_environment(&file);
        let override_file = Self::read_env_config_file(root, env)?;

        let merged = Self::merge_configs(file, override_file);
        let mut config = Self::apply_defaults(merged, env, root);
        Self::apply_env_overrides(&mut config);

        Ok(config)
    }

    fn detect_environment(file: &ConfigFile) -> Environment {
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

    fn read_config_file(root: &Path) -> Result<ConfigFile, ConfigError> {
        let path = root.join("Peninsular.toml");

        if !path.exists() {
            return Ok(ConfigFile::default());
        }

        let source = std::fs::read_to_string(&path)?;

        Ok(toml::from_str(&source)?)
    }

    fn read_env_config_file(root: &Path, env: Environment) -> Result<ConfigFile, ConfigError> {
        let path = root.join("config").join(format!("{}.toml", env.name()));

        if !path.exists() {
            return Ok(ConfigFile::default());
        }

        let source = std::fs::read_to_string(&path)?;

        Ok(toml::from_str(&source)?)
    }

    fn merge_configs(base: ConfigFile, override_: ConfigFile) -> ConfigFile {
        ConfigFile {
            application: Self::merge_optional(base.application, override_.application),
            server: Self::merge_optional(base.server, override_.server),
            database: Self::merge_optional(base.database, override_.database),
            views: Self::merge_optional(base.views, override_.views),
            sessions: Self::merge_optional(base.sessions, override_.sessions),
        }
    }

    fn merge_optional<T>(base: Option<T>, override_: Option<T>) -> Option<T> {
        override_.or(base)
    }

    fn apply_defaults(file: ConfigFile, env: Environment, root: &Path) -> Config {
        let app = file.application.unwrap_or_default();
        let server = file.server.unwrap_or_default();
        let database = file.database.unwrap_or_default();
        let views = file.views.unwrap_or_default();
        let sessions = file.sessions.unwrap_or_default();

        let views_root = views
            .root
            .map(|path| Self::resolve_path(root, &path))
            .unwrap_or_else(|| root.join("app/views"));

        Config {
            name: app.name.unwrap_or_else(|| "peninsular_app".to_string()),
            env,
            bind: server.bind.unwrap_or_else(|| "127.0.0.1:3000".to_string()),
            database_url: database
                .url
                .unwrap_or_else(|| "sqlite:./db/development.db".to_string()),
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
            default_per_page: app.default_per_page.unwrap_or(25).max(1),
        }
    }

    fn resolve_path(root: &Path, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        }
    }

    fn apply_env_overrides(config: &mut Config) {
        if let Ok(url) = std::env::var("PENINSULAR_DATABASE_URL") {
            config.database_url = url;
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

        if let Ok(value) = std::env::var("PENINSULAR_DEFAULT_PER_PAGE")
            && let Some(per_page) = value.parse::<u32>().ok().filter(|n| *n > 0)
        {
            config.default_per_page = per_page;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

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
        assert!(config.auto_migrate);
        assert_eq!(config.default_layout, "application");
        assert!(!config.secret_key.is_empty());
        assert_eq!(config.default_per_page, 25);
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
    }

    #[test]
    #[serial]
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

        temp_env::with_var("PENINSULAR_ENV", Some("test"), || {
            let config = Config::load_from(root.path()).unwrap();

            assert_eq!(config.env, Environment::Test);
            assert_eq!(config.database_url, "sqlite:./test.db");
            assert_eq!(config.name, "blog");
        });
    }

    #[test]
    #[serial]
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

        temp_env::with_vars(
            vec![
                ("PENINSULAR_DATABASE_URL", Some("postgres://localhost/app")),
                ("PENINSULAR_BIND", Some("127.0.0.1:9000")),
                ("PENINSULAR_SECRET_KEY", Some("from-env")),
                ("PENINSULAR_DEFAULT_PER_PAGE", Some("50")),
            ],
            || {
                let config = Config::load_from(root.path()).unwrap();

                assert_eq!(config.database_url, "postgres://localhost/app");
                assert_eq!(config.bind, "127.0.0.1:9000");
                assert_eq!(config.secret_key, "from-env");
                assert_eq!(config.default_per_page, 50);
            },
        );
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
