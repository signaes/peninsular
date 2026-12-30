//! Precompiled TSX component templates exposed to the runtime view engine.
//!
//! The insular site build compiles `components/**/*.tsx` to lowered templates
//! and writes them to `dist/tsx/components.json`. The runtime host does not
//! carry the `site` feature (and its oxc compiler), so it consumes that build
//! artifact instead: templates are overlaid on component imports and used for
//! fragment renders, with development-time refresh when the build rewrites the
//! manifest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use serde::Deserialize;

use crate::app::dev_reload::FileFingerprint;

use super::ViewError;

/// One precompiled TSX component resolved from the build manifest.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TsxComponent {
    /// Component tag name.
    pub name: String,

    /// Absolute path of the source `.tsx` file under the components root.
    pub source_path: PathBuf,

    /// Lowered Insular HTML template.
    pub template: String,

    /// Initial state parsed from the TSX manifest, when declared.
    pub initial_state: Option<insular::Value>,
}

/// All precompiled TSX components in a view root.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TsxManifest {
    components: BTreeMap<String, TsxComponent>,
}

impl TsxManifest {
    /// Load the precompiled manifest from `<views_root>/dist/tsx/components.json`.
    ///
    /// A missing manifest means the app has no TSX components yet.
    pub(crate) fn load(views_root: &Path) -> Result<Self, ViewError> {
        let path = views_root.join("dist/tsx/components.json");
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(err)
                if err.kind() == std::io::ErrorKind::NotFound
                    || err.kind() == std::io::ErrorKind::NotADirectory =>
            {
                return Ok(Self::default());
            }
            Err(err) => {
                return Err(ViewError::Manifest {
                    path: path.display().to_string(),
                    message: err.to_string(),
                });
            }
        };
        Self::parse(views_root, &path, &source)
    }

    fn parse(views_root: &Path, path: &Path, source: &str) -> Result<Self, ViewError> {
        let raw: RawManifest = serde_json::from_str(source).map_err(|err| ViewError::Manifest {
            path: path.display().to_string(),
            message: err.to_string(),
        })?;
        let components_root = views_root.join("components");
        let mut components = BTreeMap::new();
        for entry in raw.components {
            let source_path = components_root.join(&entry.source);
            validate_source(&entry.source, path)?;
            components.insert(
                entry.manifest.name.clone(),
                TsxComponent {
                    name: entry.manifest.name,
                    source_path,
                    template: entry.template,
                    initial_state: entry
                        .manifest
                        .state
                        .map(|state| super::json_to_value(&state.initial)),
                },
            );
        }
        Ok(Self { components })
    }

    /// Look up a TSX component by its tag name.
    pub(crate) fn get(&self, name: &str) -> Option<&TsxComponent> {
        self.components.get(name)
    }

    /// Iterate over every precompiled component in name order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &TsxComponent> {
        self.components.values()
    }
}

fn validate_source(source: &str, manifest_path: &Path) -> Result<(), ViewError> {
    let path = Path::new(source);
    let escapes = path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir));
    if escapes {
        return Err(ViewError::Manifest {
            path: manifest_path.display().to_string(),
            message: format!("TSX component source `{source}` must stay under components/"),
        });
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    components: Vec<RawComponent>,
}

#[derive(Debug, Deserialize)]
struct RawComponent {
    source: String,
    template: String,
    manifest: RawManifestFields,
}

#[derive(Debug, Deserialize)]
struct RawManifestFields {
    name: String,
    #[serde(default)]
    state: Option<RawState>,
}

#[derive(Debug, Deserialize)]
struct RawState {
    initial: serde_json::Value,
}

#[derive(Debug)]
struct TsxState {
    manifest: Arc<TsxManifest>,
    fingerprint: Option<FileFingerprint>,
}

/// Shared precompiled TSX manifest that refreshes during development builds.
#[derive(Debug, Clone)]
pub(crate) struct TsxCache {
    root: PathBuf,
    state: Arc<RwLock<TsxState>>,
}

impl TsxCache {
    /// Load the manifest once and record the build output's fingerprint.
    pub(crate) fn load(views_root: &Path) -> Result<Self, ViewError> {
        let manifest = TsxManifest::load(views_root)?;
        let fingerprint = tsx_fingerprint(views_root);
        Ok(Self {
            root: views_root.to_path_buf(),
            state: Arc::new(RwLock::new(TsxState {
                manifest: Arc::new(manifest),
                fingerprint,
            })),
        })
    }

    /// Return the current manifest, refreshing it when `refresh` is set.
    pub(crate) fn snapshot(&self, refresh: bool) -> Arc<TsxManifest> {
        if refresh {
            self.refresh();
        }
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&state.manifest)
    }

    fn refresh(&self) {
        let current = tsx_fingerprint(&self.root);
        {
            let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
            if state.fingerprint == current {
                return;
            }
        }
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        if state.fingerprint == current {
            return;
        }
        match TsxManifest::load(&self.root) {
            Ok(manifest) => {
                state.manifest = Arc::new(manifest);
                state.fingerprint = current;
            }
            Err(err) => {
                tracing::warn!(
                    "failed to refresh TSX component manifest: {err}; keeping the last loaded manifest"
                );
                state.fingerprint = current;
            }
        }
    }
}

fn tsx_fingerprint(views_root: &Path) -> Option<FileFingerprint> {
    FileFingerprint::read(&views_root.join("dist/tsx/components.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_manifest_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = TsxManifest::load(dir.path()).unwrap();
        assert_eq!(manifest.iter().count(), 0);
    }

    #[test]
    fn rejects_parent_traversal_and_invalid_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dist/tsx/components.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"components":[{"source":"../escape.tsx","template":"<p>x</p>","manifest":{"name":"x"}}]}"#,
        )
        .unwrap();
        let error = TsxManifest::load(dir.path()).unwrap_err();
        assert!(matches!(error, ViewError::Manifest { .. }));
        std::fs::write(&path, "not json").unwrap();
        let error = TsxManifest::load(dir.path()).unwrap_err();
        assert!(matches!(error, ViewError::Manifest { .. }));
    }
}
