//! Development reload stamp written after every build outcome.

use std::fs;
use std::path::Path;

/// Stamp file inside `dist` that the app's dev reload fingerprint watches.
pub(crate) const RELOAD_STAMP: &str = ".reload";

/// Increment the reload stamp under `views_root/dist` and return its new value.
///
/// `counter` carries the last value written by this process because a clean
/// build removes `dist` (including the stamp) before the next outcome is
/// recorded. The next value is one past the larger of `counter` and the value
/// currently on disk, so a fresh process continues an existing stamp and a
/// clean build still advances the counter deterministically.
pub(crate) fn touch_reload(views_root: &Path, counter: &mut u64) -> std::io::Result<u64> {
    let dist = views_root.join("dist");
    fs::create_dir_all(&dist)?;

    let path = dist.join(RELOAD_STAMP);
    let on_disk = fs::read_to_string(&path)
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .unwrap_or(0);
    *counter = (*counter).max(on_disk).wrapping_add(1);

    fs::write(&path, format!("{}\n", *counter))?;

    Ok(*counter)
}
