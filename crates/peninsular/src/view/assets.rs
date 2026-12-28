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

    /// URL of the generated design-token stylesheet, when the build has one.
    pub fn tokens_url(&self) -> Option<&str> {
        self.tokens.as_deref()
    }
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
