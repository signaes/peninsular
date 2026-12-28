//! Polling watcher for the views root.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// Build output directory relative to the views root.
const DIST: &str = "dist";

/// Size and modification time of a watched file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub(crate) modified: Option<SystemTime>,
    pub(crate) size: u64,
}

/// Watched files keyed by path relative to the views root.
pub(crate) type Snapshot = BTreeMap<PathBuf, FileStamp>;

/// Collect size and modification time for every file under `views_root`,
/// skipping the `dist` build output.
pub(crate) fn snapshot(views_root: &Path) -> Snapshot {
    let mut files = Snapshot::new();
    visit(views_root, Path::new(""), &mut files);
    files
}

fn visit(views_root: &Path, relative: &Path, files: &mut Snapshot) {
    let Ok(entries) = fs::read_dir(views_root.join(relative)) else {
        return;
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let child = relative.join(entry.file_name());

        if file_type.is_dir() {
            if child == Path::new(DIST) {
                continue;
            }
            visit(views_root, &child, files);
            continue;
        }

        if !file_type.is_file() {
            continue;
        }

        let Ok(metadata) = entry.metadata() else {
            continue;
        };

        files.insert(
            child,
            FileStamp {
                modified: metadata.modified().ok(),
                size: metadata.len(),
            },
        );
    }
}

/// Paths added, removed, or modified between two snapshots, in sorted order.
pub(crate) fn changed_paths(previous: &Snapshot, current: &Snapshot) -> Vec<PathBuf> {
    let mut changed = Vec::new();

    for (path, stamp) in current {
        if previous.get(path) != Some(stamp) {
            changed.push(path.clone());
        }
    }

    for path in previous.keys() {
        if !current.contains_key(path) {
            changed.push(path.clone());
        }
    }

    changed.sort();
    changed
}

/// Whether any changed path belongs to the watched views sources.
///
/// Paths inside the `dist` build output and paths outside `views_root` do not
/// trigger a rebuild, so the build's own writes never retrigger it.
pub(crate) fn should_rebuild(changed: &[PathBuf], views_root: &Path) -> bool {
    changed.iter().any(|path| is_watched(path, views_root))
}

fn is_watched(path: &Path, views_root: &Path) -> bool {
    let is_outside_absolute = path.is_absolute() && !path.starts_with(views_root);

    if is_outside_absolute {
        return false;
    }

    let relative = path.strip_prefix(views_root).unwrap_or(path);
    let mut components = relative.components();

    let Some(first) = components.next() else {
        return false;
    };

    if !matches!(first, Component::Normal(_)) || first.as_os_str() == std::ffi::OsStr::new(DIST) {
        return false;
    }

    components.all(|component| matches!(component, Component::Normal(_)))
}
