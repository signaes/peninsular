//! View rendering helpers built on `insular`.

use std::path::{Path, PathBuf};

use insular::{Props, Value, ViewEngine, ViewEngineError};
use serde::Serialize;

pub use page::{Fragment, Page, PageOrFragment};

mod axum;
mod page;

/// A loaded view engine that renders `insular` pages and components.
#[derive(Debug, Clone)]
pub struct View {
    engine: ViewEngine,
    root: PathBuf,
}

/// Errors that can occur while rendering views.
#[derive(Debug, thiserror::Error)]
pub enum ViewError {
    /// The underlying `insular` engine returned an error.
    #[error("render error: {0}")]
    Engine(#[from] ViewEngineError),

    /// Failed to serialize props to JSON.
    #[error("props serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// A requested view resource was not found.
    #[error("{kind} `{name}` not found")]
    NotFound {
        /// What kind of resource was missing.
        kind: &'static str,

        /// The name or path that was requested.
        name: String,
    },
}

impl From<ViewError> for crate::Error {
    fn from(err: ViewError) -> Self {
        match err {
            ViewError::NotFound { .. } => crate::Error::NotFound,
            other => crate::Error::View(other.to_string()),
        }
    }
}

impl View {
    /// Load the view engine from the given view-root directory.
    pub fn load(views_root: impl AsRef<Path>) -> Result<Self, ViewError> {
        let root = views_root.as_ref().to_path_buf();
        let engine = ViewEngine::load(&root)?;

        Ok(Self { engine, root })
    }

    /// Render a page by name through the default layout.
    pub fn render_page(&self, name: &str, props: impl Serialize) -> Result<Page, ViewError> {
        Page::from_template(self, name, props)
    }

    /// Render a component by tag name.
    pub fn render_component(
        &self,
        tag: &str,
        props: impl Serialize,
    ) -> Result<Fragment, ViewError> {
        Fragment::from_component(self, tag, props)
    }

    /// Return the path to the view root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Return a reference to the underlying `insular` engine.
    pub fn engine(&self) -> &ViewEngine {
        &self.engine
    }
}

/// Serialize any `Serialize` value into `insular::Props`.
pub fn serialize_props(value: impl Serialize) -> Result<Props, serde_json::Error> {
    let json = serde_json::to_value(value)?;

    Ok(json_to_props(&json))
}

fn json_to_props(value: &serde_json::Value) -> Props {
    match json_to_value(value) {
        Value::Map(map) => map,
        other => {
            let mut map = std::collections::BTreeMap::new();
            map.insert("value".to_string(), other);
            map
        }
    }
}

fn json_to_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else {
                Value::Float(n.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(s) => Value::from(s.clone()),
        serde_json::Value::Array(a) => Value::List(a.iter().map(json_to_value).collect()),
        serde_json::Value::Object(o) => Value::Map(
            o.iter()
                .map(|(k, v)| (k.clone(), json_to_value(v)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_to_value_converts_all_variants() {
        let json = serde_json::json!({
            "name": "Ada",
            "age": 42,
            "active": true,
            "score": 2.71,
            "tags": ["one", "two"],
            "nested": {"a": 1}
        });

        let value = json_to_value(&json);

        assert_eq!(value.get("name").and_then(|v| v.as_str()), Some("Ada"));
        assert_eq!(value.get("age"), Some(&Value::Int(42)));
        assert_eq!(value.get("active"), Some(&Value::Bool(true)));
    }

    #[test]
    fn serialize_props_converts_object_to_props() {
        #[derive(Serialize)]
        struct PageProps {
            title: String,
        }

        let props = serialize_props(PageProps {
            title: "Hello".to_string(),
        })
        .unwrap();

        assert_eq!(props.get("title").and_then(|v| v.as_str()), Some("Hello"));
    }
}
