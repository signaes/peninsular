//! Runtime asset manifest cache with development refresh.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use crate::app::dev_reload::FileFingerprint;

use super::ViewError;
use super::assets::AssetManifest;

/// Fingerprint of the build outputs the manifest derives from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ManifestFingerprint {
    manifest: Option<FileFingerprint>,
    tokens: Option<FileFingerprint>,
}

impl ManifestFingerprint {
    fn read(views_root: &Path) -> Self {
        let dist = views_root.join("dist");

        Self {
            manifest: FileFingerprint::read(&dist.join("assets.json")),
            tokens: FileFingerprint::read(&dist.join("insular-tokens.css")),
        }
    }
}

#[derive(Debug)]
struct ManifestState {
    manifest: Arc<AssetManifest>,
    fingerprint: ManifestFingerprint,
}

/// Shared asset manifest that refreshes in development when the build changes.
#[derive(Debug, Clone)]
pub(crate) struct ManifestCache {
    root: PathBuf,
    state: Arc<RwLock<ManifestState>>,
}

impl ManifestCache {
    /// Load the manifest once and record the build outputs' fingerprint.
    pub(crate) fn load(views_root: &Path) -> Result<Self, ViewError> {
        let fingerprint = ManifestFingerprint::read(views_root);
        let manifest = AssetManifest::load(views_root)?;

        Ok(Self {
            root: views_root.to_path_buf(),
            state: Arc::new(RwLock::new(ManifestState {
                manifest: Arc::new(manifest),
                fingerprint,
            })),
        })
    }

    /// Return the current manifest, refreshing it first when `refresh` is set.
    ///
    /// A missing or unparsable manifest during a refresh keeps the last loaded
    /// manifest and logs a warning.
    pub(crate) fn snapshot(&self, refresh: bool) -> Arc<AssetManifest> {
        if refresh {
            self.refresh();
        }

        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);

        Arc::clone(&state.manifest)
    }

    fn refresh(&self) {
        let current = ManifestFingerprint::read(&self.root);

        if !self.fingerprint_changed(current) {
            return;
        }

        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);

        self.apply_refresh(&mut state, current);
    }

    fn fingerprint_changed(&self, current: ManifestFingerprint) -> bool {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);

        state.fingerprint != current
    }

    fn apply_refresh(&self, state: &mut ManifestState, current: ManifestFingerprint) {
        if manifest_disappeared(state.fingerprint, current) {
            tracing::warn!(
                path = %self.root.join("dist/assets.json").display(),
                "asset manifest is missing; keeping the last loaded manifest"
            );
            state.fingerprint = current;
            return;
        }

        self.reload(state, current);
    }

    fn reload(&self, state: &mut ManifestState, current: ManifestFingerprint) {
        match AssetManifest::load(&self.root) {
            Ok(manifest) => {
                state.manifest = Arc::new(manifest);
                state.fingerprint = current;
            }
            Err(err) => {
                tracing::warn!(
                    "failed to refresh asset manifest: {err}; keeping the last loaded manifest"
                );
                state.fingerprint = current;
            }
        }
    }
}

fn manifest_disappeared(previous: ManifestFingerprint, current: ManifestFingerprint) -> bool {
    previous.manifest.is_some() && current.manifest.is_none()
}
