//! Built asset manifest loaded from `<views root>/dist/assets.json`.

use std::collections::BTreeMap;
use std::path::Path;

use super::ViewError;

/// Logical URL for the generated design-token stylesheet.
const TOKENS_LOGICAL: &str = "/insular-tokens.css";

/// Fallback URL for the design-token stylesheet on disk.
const TOKENS_URL: &str = "/insular-tokens.css";

/// Runtime asset manifest mapping logical URLs to built URLs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetManifest {
    assets: BTreeMap<String, String>,
    tokens: Option<String>,
}

impl AssetManifest {
    /// Load `dist/assets.json` under `views_root` when it exists.
    pub fn load(views_root: &Path) -> Result<Self, ViewError> {
        let dist = views_root.join("dist");
        let manifest_path = dist.join("assets.json");

        let assets = match manifest_path.exists() {
            true => read_manifest(&manifest_path)?,
            false => BTreeMap::new(),
        };

        let tokens = assets
            .get(TOKENS_LOGICAL)
            .filter(|url| !url.is_empty())
            .cloned()
            .or_else(|| {
                dist.join("insular-tokens.css")
                    .is_file()
                    .then(|| TOKENS_URL.to_string())
            });

        Ok(Self { assets, tokens })
    }

    /// Resolve a logical static name to its built URL, keeping `/static/<name>`
    /// when the manifest or entry is absent.
    pub fn resolve_static(&self, name: &str) -> String {
        let normalized = name.trim_start_matches('/').replace('\\', "/");
        let logical = format!("/static/{normalized}");

        self.assets
            .get(&logical)
            .filter(|url| !url.is_empty())
            .cloned()
            .unwrap_or(logical)
    }

    /// Resolve a logical component asset URL (`/components/<stem>.js` or
    /// `/components/<stem>.css`) to its built URL, keeping the logical URL
    /// when the manifest or entry is absent.
    pub(crate) fn resolve_component(&self, logical_url: &str) -> String {
        let normalized = logical_url.trim_start_matches('/').replace('\\', "/");
        let logical = format!("/{normalized}");

        self.assets
            .get(&logical)
            .filter(|url| !url.is_empty())
            .cloned()
            .unwrap_or(logical)
    }

    /// URL of the generated design-token stylesheet, when the build has one.
    pub fn tokens_url(&self) -> Option<&str> {
        self.tokens.as_deref()
    }

    /// Resolve an HTTP request path to the built file's path relative to
    /// `<views root>/dist`.
    ///
    /// Accepts the logical tokens URL, its built URL, `/static/<name>` logical
    /// names from the manifest, `/static/<built>` paths, `/components/<name>`
    /// logical and built paths from the manifest, and generated
    /// `/salt-<hash>.js` and `/motion-<hash>.js` runtime bundles written under
    /// `dist` at render time.
    /// Returns `None` for paths outside the served asset namespace.
    pub(crate) fn resolve_request_path(&self, request_path: &str) -> Option<String> {
        if let Some(tokens) = self.tokens.as_deref()
            && (request_path == TOKENS_LOGICAL || request_path == tokens)
        {
            return Some(tokens.trim_start_matches('/').to_string());
        }

        if let Some(name) = runtime_bundle_name(request_path, "salt-") {
            return Some(name.to_string());
        }

        if let Some(name) = runtime_bundle_name(request_path, "motion-") {
            return Some(name.to_string());
        }

        if request_path.starts_with("/components/") {
            return self.resolve_component_request(request_path);
        }

        if let Some(name) = request_path.strip_prefix("/islands/") {
            let safe = !name.is_empty() && is_safe_relative_path(name);
            return safe.then(|| format!("islands/{name}"));
        }

        let name = request_path.strip_prefix("/static/")?;
        let built = self.resolve_static(name);
        let relative = built.strip_prefix("/static/")?;

        Some(format!("static/{relative}"))
    }

    fn resolve_component_request(&self, request_path: &str) -> Option<String> {
        let name = request_path.strip_prefix("/components/")?;

        if name.is_empty() {
            return None;
        }

        let logical = format!("/components/{}", name.replace('\\', "/"));
        let built = self.resolve_component(&logical);
        let relative = built.strip_prefix("/components/")?;
        let safe = !relative.is_empty() && is_safe_relative_path(relative);

        safe.then(|| format!("components/{relative}"))
    }
}

/// Whether every component of `relative` is a normal path segment.
fn is_safe_relative_path(relative: &str) -> bool {
    !relative.contains('\\')
        && Path::new(relative)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

/// Return the file name when `request_path` names a top-level runtime bundle
/// with the given prefix (`salt-<hash>.js` or `motion-<hash>.js`).
fn runtime_bundle_name<'a>(request_path: &'a str, prefix: &str) -> Option<&'a str> {
    let name = request_path.strip_prefix('/')?;
    let hash = name.strip_prefix(prefix)?.strip_suffix(".js")?;
    let is_hash = !hash.is_empty() && hash.bytes().all(|byte| byte.is_ascii_hexdigit());

    is_hash.then_some(name)
}

fn read_manifest(path: &Path) -> Result<BTreeMap<String, String>, ViewError> {
    let source = std::fs::read_to_string(path).map_err(|err| manifest_error(path, &err))?;
    let wire: BTreeMap<String, String> =
        serde_json::from_str(&source).map_err(|err| manifest_error(path, &err))?;

    Ok(wire)
}

fn manifest_error(path: &Path, err: &dyn std::fmt::Display) -> ViewError {
    ViewError::Manifest {
        path: path.display().to_string(),
        message: err.to_string(),
    }
}

#[cfg(test)]
mod tests;
