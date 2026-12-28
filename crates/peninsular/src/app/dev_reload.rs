//! Development live-reload SSE endpoint and build-output change detection.

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::AppState;
use crate::view::reload::RELOAD_ENDPOINT;

/// Path of the development reload event stream.
pub(crate) const EVENTS_PATH: &str = RELOAD_ENDPOINT;

/// How often the connection task checks the built outputs.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// How often the SSE response sends a keep-alive comment.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(15);

/// Stamp file `peninsular dev` bumps after every build outcome, including
/// template-only rebuilds that leave `assets.json` and the tokens untouched.
const RELOAD_STAMP: &str = ".reload";

/// Fingerprint of one built file: modification time and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileFingerprint {
    modified: Option<SystemTime>,
    size: u64,
}

impl FileFingerprint {
    pub(crate) fn read(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;

        Some(Self {
            modified: metadata.modified().ok(),
            size: metadata.len(),
        })
    }
}

/// Snapshot of the files the insular build rewrites plus the dev reload stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AssetsFingerprint {
    manifest: Option<FileFingerprint>,
    tokens: Option<FileFingerprint>,
    reload: Option<FileFingerprint>,
}

impl AssetsFingerprint {
    pub(crate) fn read(views_root: &Path) -> Self {
        let dist = views_root.join("dist");

        Self {
            manifest: FileFingerprint::read(&dist.join("assets.json")),
            tokens: FileFingerprint::read(&dist.join("insular-tokens.css")),
            reload: FileFingerprint::read(&dist.join(RELOAD_STAMP)),
        }
    }
}

/// Whether a tracked file changed between two fingerprints.
///
/// Appearing and disappearing both count as changes; two absent files and
/// identical mtime/size pairs do not.
pub(crate) fn file_changed(
    previous: Option<FileFingerprint>,
    current: Option<FileFingerprint>,
) -> bool {
    previous != current
}

/// Whether any build output changed since the previous snapshot.
pub(crate) fn assets_changed(previous: &AssetsFingerprint, current: &AssetsFingerprint) -> bool {
    file_changed(previous.manifest, current.manifest)
        || file_changed(previous.tokens, current.tokens)
        || file_changed(previous.reload, current.reload)
}

/// `GET /__peninsular/dev/events`: stream a reload event when built assets change.
pub(crate) async fn events(State(state): State<AppState>) -> Response {
    let views_root = state.view.root().to_path_buf();
    let initial = AssetsFingerprint::read(&views_root);
    let (sender, receiver) = mpsc::channel::<Result<Event, Infallible>>(4);

    tokio::spawn(watch_assets(views_root, initial, sender));

    Sse::new(ReceiverStream::new(receiver))
        .keep_alive(KeepAlive::new().interval(KEEP_ALIVE_INTERVAL))
        .into_response()
}

async fn watch_assets(
    views_root: PathBuf,
    mut previous: AssetsFingerprint,
    sender: mpsc::Sender<Result<Event, Infallible>>,
) {
    loop {
        tokio::time::sleep(POLL_INTERVAL).await;

        if sender.is_closed() {
            break;
        }

        let current = AssetsFingerprint::read(&views_root);

        if !assets_changed(&previous, &current) {
            continue;
        }

        previous = current;

        if sender
            .send(Ok(Event::default().data("reload")))
            .await
            .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
