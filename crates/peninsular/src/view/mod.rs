//! View rendering helpers built on `insular`.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use insular::{Props, Value, ViewEngine, ViewEngineError};
use serde::Serialize;

pub use page::{Fragment, Page, PageOrFragment};

mod assets;
mod axum;
mod component_assets;
mod functions;
mod islands;
mod manifest_cache;
mod motion;
mod page;
mod props;
pub(crate) mod reload;
mod render;
#[cfg(test)]
mod runtime_tests;
mod salt;
mod tokens;
mod tsx;

use crate::config::Environment;
pub(crate) use assets::AssetManifest;
use manifest_cache::ManifestCache;
use render::RenderContext;
use tsx::TsxCache;

/// A loaded view engine that renders `insular` pages and components.
#[derive(Debug, Clone)]
pub struct View {
    engine: ViewEngine,
    root: PathBuf,
    manifest: ManifestCache,
    tsx: TsxCache,
    environment: Environment,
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

    /// Failed to read or parse the built asset manifest.
    #[error("asset manifest error at `{path}`: {message}")]
    Manifest {
        /// Path to the manifest file.
        path: String,

        /// Parse or read error message.
        message: String,
    },

    /// Failed to write a generated view asset.
    #[error("asset write error at `{path}`: {message}")]
    AssetWrite {
        /// Path to the asset file.
        path: String,

        /// Write error message.
        message: String,
    },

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
        let manifest = ManifestCache::load(&root)?;
        let tsx = TsxCache::load(&root)?;

        Ok(Self {
            engine,
            root,
            manifest,
            tsx,
            environment: Environment::Production,
        })
    }

    /// Bind this view to an application environment.
    pub(crate) fn with_environment(mut self, environment: Environment) -> Self {
        self.environment = environment;
        self
    }

    /// Whether full pages should inject the development reload script.
    pub(crate) fn live_reload_enabled(&self) -> bool {
        self.environment == Environment::Development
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

    /// Return a snapshot of the runtime asset manifest from `dist/assets.json`.
    ///
    /// In development the snapshot is refreshed when `dist/assets.json` or the
    /// tokens stylesheet changes, so pages and the asset fallback pick up
    /// rebuilt hashes without a restart. Production keeps the manifest loaded
    /// at startup.
    pub(crate) fn manifest(&self) -> Arc<AssetManifest> {
        self.manifest
            .snapshot(self.environment == Environment::Development)
    }

    /// Return the current precompiled TSX component manifest.
    ///
    /// Development refreshes it when the insular build rewrites
    /// `dist/tsx/components.json`; production keeps the startup snapshot.
    pub(crate) fn tsx_manifest(&self) -> Arc<tsx::TsxManifest> {
        self.tsx
            .snapshot(self.environment == Environment::Development)
    }
}

/// A view bound to one request's session context.
///
/// Returned by [`ControllerContext::view`](crate::ControllerContext::view).
/// It dereferences to [`View`] and supplies request-scoped template helpers,
/// such as `csrf_token()`, while rendering.
#[derive(Debug, Clone)]
pub struct RequestView<'a> {
    view: &'a View,
    csrf_token: Option<String>,
}

impl<'a> RequestView<'a> {
    pub(crate) fn new(view: &'a View, csrf_token: Option<String>) -> Self {
        Self { view, csrf_token }
    }

    /// Render a page by name through the default layout.
    pub fn render_page(&self, name: &str, props: impl Serialize) -> Result<Page, ViewError> {
        let context = RenderContext::with_csrf_token(self.csrf_token.as_deref());
        Page::from_template_with_context(self.view, name, props, &context)
    }

    /// Render a component by tag name.
    pub fn render_component(
        &self,
        tag: &str,
        props: impl Serialize,
    ) -> Result<Fragment, ViewError> {
        let context = RenderContext::with_csrf_token(self.csrf_token.as_deref());
        Fragment::from_component_with_context(self.view, tag, props, &context)
    }
}

impl Deref for RequestView<'_> {
    type Target = View;

    fn deref(&self) -> &Self::Target {
        self.view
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

pub(crate) fn json_to_value(value: &serde_json::Value) -> Value {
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

    #[test]
    fn json_conversion_handles_null_float_array_and_object() {
        let json = serde_json::json!({
            "nothing": null,
            "ratio": 1.5,
            "items": [1, "two"],
            "nested": {"key": "value"},
        });

        let value = json_to_value(&json);

        assert_eq!(value.get("nothing"), Some(&Value::Null));
        assert_eq!(value.get("ratio"), Some(&Value::Float(1.5)));
        assert!(matches!(
            value.get("items"),
            Some(Value::List(items)) if items.len() == 2
        ));
        assert_eq!(
            value
                .get("nested")
                .and_then(|v| v.get("key"))
                .and_then(|v| v.as_str()),
            Some("value")
        );

        let props = serialize_props("plain").unwrap();
        assert_eq!(props.get("value").and_then(|v| v.as_str()), Some("plain"));
    }

    fn view_fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("views");
        std::fs::create_dir_all(root.join("layouts")).unwrap();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("components")).unwrap();
        std::fs::write(root.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
        std::fs::write(
            root.join("layouts/application.html"),
            "<html><body><slot></slot></body></html>",
        )
        .unwrap();
        std::fs::write(root.join("pages/hello.html"), "<h1>{{ title }}</h1>").unwrap();
        std::fs::write(
            root.join("components/badge.html"),
            "<span>{{ label }}</span>",
        )
        .unwrap();
        dir
    }

    #[tokio::test]
    async fn renders_pages_fragments_and_axum_responses() {
        use ::axum::http::StatusCode;
        use ::axum::response::IntoResponse;

        use super::page::render_nodes;

        let dir = view_fixture();
        let root = dir.path().join("views");
        let view = View::load(&root).unwrap();
        assert_eq!(view.root(), root);
        assert_eq!(view.engine().root(), root);

        let page = view
            .render_page("hello", serde_json::json!({"title": "Hello"}))
            .unwrap();
        assert!(render_nodes(&page.nodes).contains("Hello"));

        let page = page.with_title("Greeting").with_status(StatusCode::CREATED);
        assert_eq!(page.title.as_deref(), Some("Greeting"));
        let response = page.into_response();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(
            response.headers().get("content-type").unwrap(),
            "text/html; charset=utf-8"
        );
        let body = ::axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&body).contains("Hello"));

        let fragment = view
            .render_component("badge", serde_json::json!({"label": "New"}))
            .unwrap();
        assert!(render_nodes(&fragment.nodes).contains("New"));
        let fragment = fragment.with_status(StatusCode::ACCEPTED);
        let response = fragment.clone().into_response();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let body = ::axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&body).contains("New"));

        let raw =
            Fragment::from_template(&view, "hello", serde_json::json!({"title": "Raw"})).unwrap();
        assert!(render_nodes(&raw.nodes).contains("Raw"));

        let page_variant: PageOrFragment = page_from(&view).into();
        let response = page_variant.into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let fragment_variant: PageOrFragment = fragment.into();
        let response = fragment_variant.into_response();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
    }

    fn page_from(view: &View) -> Page {
        view.render_page("hello", serde_json::json!({"title": "Wrapped"}))
            .unwrap()
    }

    #[test]
    fn view_errors_map_to_framework_errors() {
        let dir = view_fixture();
        let view = View::load(dir.path().join("views")).unwrap();

        let missing_page = view
            .render_page("missing", serde_json::json!({}))
            .unwrap_err();
        assert!(matches!(
            crate::Error::from(missing_page),
            crate::Error::View(_)
        ));

        let not_found = ViewError::NotFound {
            kind: "page",
            name: "missing".into(),
        };
        assert!(matches!(
            crate::Error::from(not_found),
            crate::Error::NotFound
        ));

        let missing_component = view
            .render_component("missing", serde_json::json!({}))
            .unwrap_err();
        assert!(matches!(
            crate::Error::from(missing_component),
            crate::Error::View(_)
        ));
    }
}
