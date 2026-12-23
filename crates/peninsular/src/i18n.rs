//! Internationalization support.
//!
//! Peninsular loads locale catalogs from `config/locales/<locale>.toml`. Each
//! file is a TOML document whose keys can be flat or nested; nested tables are
//! flattened into dot-notation keys. Missing translations fall back to the
//! translation key itself, so controllers can safely call `ctx.i18n().t("...")`
//! even before translations are written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Errors that can occur while loading translations.
#[derive(Debug, thiserror::Error)]
pub enum I18nError {
    /// I/O error reading a locale file or directory.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// TOML parse error.
    #[error("toml parse error: {0}")]
    Toml(#[from] toml::de::Error),
}

/// A loaded collection of locale catalogs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct I18n {
    default_locale: String,
    locales_root: PathBuf,
    catalogs: BTreeMap<String, Catalog>,
}

impl I18n {
    /// Create an empty i18n bundle with the given default locale.
    ///
    /// `t` will always return the requested key, which is useful in tests or
    /// before any translation files exist.
    pub fn empty(default_locale: impl Into<String>) -> Self {
        Self {
            default_locale: default_locale.into(),
            locales_root: PathBuf::new(),
            catalogs: BTreeMap::new(),
        }
    }

    /// Load all locale catalogs from `config/locales/` under the project root.
    ///
    /// If the directory does not exist, an empty bundle is returned and no
    /// error is raised.
    pub fn load(project_root: impl AsRef<Path>) -> Result<Self, I18nError> {
        Self::load_with_locale(project_root, "en")
    }

    /// Load locale catalogs and set the default locale.
    pub fn load_with_locale(
        project_root: impl AsRef<Path>,
        default_locale: impl Into<String>,
    ) -> Result<Self, I18nError> {
        let project_root = project_root.as_ref().to_path_buf();
        let locales_root = project_root.join("config").join("locales");
        let default_locale = default_locale.into();

        if !locales_root.exists() {
            return Ok(Self {
                default_locale,
                locales_root,
                catalogs: BTreeMap::new(),
            });
        }

        let mut catalogs = BTreeMap::new();
        for entry in std::fs::read_dir(&locales_root)? {
            let entry = entry?;
            let path = entry.path();

            if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
                continue;
            }

            let locale = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("unknown")
                .to_string();

            let source = std::fs::read_to_string(&path)?;
            let value: toml::Value = toml::from_str(&source)?;
            let messages = flatten_value("", &value);

            catalogs.insert(locale, Catalog { messages });
        }

        Ok(Self {
            default_locale,
            locales_root,
            catalogs,
        })
    }

    /// Return the default locale.
    pub fn default_locale(&self) -> &str {
        &self.default_locale
    }

    /// Return the directory from which locale files were loaded.
    pub fn locales_root(&self) -> &Path {
        &self.locales_root
    }

    /// Translate a key using the default locale, falling back to the key itself.
    pub fn t(&self, key: &str) -> String {
        self.t_with_locale(&self.default_locale, key)
    }

    /// Translate a key using the given locale, falling back to the key itself.
    pub fn t_with_locale(&self, locale: &str, key: &str) -> String {
        self.catalogs
            .get(locale)
            .and_then(|catalog| catalog.messages.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Return the loaded catalog for a locale, if any.
    pub fn catalog(&self, locale: &str) -> Option<&Catalog> {
        self.catalogs.get(locale)
    }
}

/// A single locale catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    messages: BTreeMap<String, String>,
}

impl Catalog {
    /// Return the message for a key, if it exists.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.messages.get(key).map(|s| s.as_str())
    }

    /// Return all loaded keys.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.messages.keys().map(|s| s.as_str())
    }
}

fn flatten_value(prefix: &str, value: &toml::Value) -> BTreeMap<String, String> {
    let mut messages = BTreeMap::new();

    match value {
        toml::Value::String(text) => {
            messages.insert(prefix.to_string(), text.clone());
        }
        toml::Value::Table(table) => {
            for (key, child) in table {
                let full_key = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                messages.extend(flatten_value(&full_key, child));
            }
        }
        _ => {
            // Non-string, non-table values are ignored. Arrays and integers
            // are not valid message values in this simple catalog format.
        }
    }

    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_i18n_returns_key() {
        let i18n = I18n::empty("en");
        assert_eq!(i18n.t("hello"), "hello");
        assert_eq!(i18n.t_with_locale("pt", "hello"), "hello");
    }

    #[test]
    fn load_flat_translations() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config/locales")).unwrap();
        std::fs::write(
            dir.path().join("config/locales/en.toml"),
            r#"hello = "Hello"
goodbye = "Goodbye""#,
        )
        .unwrap();

        let i18n = I18n::load(dir.path()).unwrap();
        assert_eq!(i18n.t("hello"), "Hello");
        assert_eq!(i18n.t("goodbye"), "Goodbye");
        assert_eq!(i18n.t("missing"), "missing");
    }

    #[test]
    fn load_nested_translations() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config/locales")).unwrap();
        std::fs::write(
            dir.path().join("config/locales/en.toml"),
            r#"
[users]
index.title = "All users"
show.title = "User details"
"#,
        )
        .unwrap();

        let i18n = I18n::load(dir.path()).unwrap();
        assert_eq!(i18n.t("users.index.title"), "All users");
        assert_eq!(i18n.t("users.show.title"), "User details");
    }

    #[test]
    fn load_multiple_locales() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config/locales")).unwrap();
        std::fs::write(
            dir.path().join("config/locales/en.toml"),
            r#"hello = "Hello""#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("config/locales/pt.toml"),
            r#"hello = "Olá""#,
        )
        .unwrap();

        let i18n = I18n::load_with_locale(dir.path(), "pt").unwrap();
        assert_eq!(i18n.t("hello"), "Olá");
        assert_eq!(i18n.t_with_locale("en", "hello"), "Hello");
    }

    #[test]
    fn catalog_keys_are_sorted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config/locales")).unwrap();
        std::fs::write(
            dir.path().join("config/locales/en.toml"),
            r#"zebra = "Z"
alpha = "A"
middle = "M""#,
        )
        .unwrap();

        let i18n = I18n::load(dir.path()).unwrap();
        let keys: Vec<_> = i18n.catalog("en").unwrap().keys().collect();

        assert_eq!(keys, vec!["alpha", "middle", "zebra"]);
    }

    #[test]
    fn missing_locales_directory_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let i18n = I18n::load(dir.path()).unwrap();
        assert_eq!(i18n.t("anything"), "anything");
    }

    #[test]
    fn exposes_metadata_and_catalog_access() {
        let empty = I18n::empty("pt");
        assert_eq!(empty.default_locale(), "pt");
        assert_eq!(empty.locales_root(), Path::new(""));
        assert!(empty.catalog("pt").is_none());

        let dir = tempfile::tempdir().unwrap();
        let locales = dir.path().join("config/locales");
        std::fs::create_dir_all(&locales).unwrap();
        std::fs::write(
            locales.join("en.toml"),
            "hello = \"Hello\"\ncount = 3\n[nested]\nkey = \"Value\"\n",
        )
        .unwrap();
        std::fs::write(locales.join("notes.txt"), "ignored").unwrap();

        let i18n = I18n::load(dir.path()).unwrap();
        assert_eq!(i18n.locales_root(), locales);
        let catalog = i18n.catalog("en").unwrap();
        assert_eq!(catalog.get("hello"), Some("Hello"));
        assert_eq!(catalog.get("nested.key"), Some("Value"));
        assert_eq!(catalog.get("count"), None);
        assert_eq!(catalog.get("missing"), None);
    }

    #[test]
    fn invalid_toml_and_unreadable_root_return_errors() {
        let dir = tempfile::tempdir().unwrap();
        let locales = dir.path().join("config/locales");
        std::fs::create_dir_all(&locales).unwrap();
        std::fs::write(locales.join("en.toml"), "not valid = {").unwrap();
        assert!(matches!(I18n::load(dir.path()), Err(I18nError::Toml(_))));

        let file_root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(file_root.path().join("config")).unwrap();
        std::fs::write(file_root.path().join("config/locales"), "not a directory").unwrap();
        assert!(matches!(
            I18n::load(file_root.path()),
            Err(I18nError::Io(_))
        ));
    }
}
