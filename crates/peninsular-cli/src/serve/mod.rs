//! `peninsular serve` development server.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result};
use insular::{BuildOptions, BuildReport, Site, SiteError};
use peninsular::Config;

mod watch;

#[cfg(test)]
mod tests;

/// How often the views root is polled for changes.
const POLL_INTERVAL: Duration = Duration::from_millis(300);

/// Run the development server loop.
///
/// Loads the config, applies migrations, builds the views, starts the app with
/// `cargo run`, and rebuilds the views whenever a watched file changes.
/// Returns the application's exit code.
pub async fn run(root: &Path) -> Result<i32> {
    let config = load_config(root)?;
    crate::migrate::run_in(root, config.clone()).await?;
    let report = build_views(&config.views_root)
        .map_err(|err| anyhow::anyhow!("view build failed:\n{err}"))?;
    log_build(&report);

    let mut snapshot = watch::snapshot(&config.views_root);
    let mut child = tokio::process::Command::from(app_command(root))
        .spawn()
        .context("failed to spawn `cargo run`")?;

    tracing::info!("serving at {}", serve_url(&config.bind));

    let mut ticker = tokio::time::interval(POLL_INTERVAL);

    loop {
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                stop_child(&mut child).await;
                return Ok(0);
            }
            status = child.wait() => {
                let status = status.context("failed to wait for application process")?;
                // A signal-terminated child (for example Ctrl-C reaching the
                // whole process group) is a clean stop, not a failure.
                return Ok(status.code().unwrap_or(0));
            }
            _ = ticker.tick() => {
                let current = watch::snapshot(&config.views_root);
                let changed = watch::changed_paths(&snapshot, &current);
                snapshot = current;

                if watch::should_rebuild(&changed, &config.views_root) {
                    rebuild_views(&config.views_root);
                }
            }
        }
    }
}

fn load_config(root: &Path) -> Result<Config> {
    if !root.join("Peninsular.toml").is_file() {
        anyhow::bail!(
            "`{}` is not a Peninsular app (Peninsular.toml not found)",
            root.display()
        );
    }

    if !root.join("Cargo.toml").is_file() {
        anyhow::bail!(
            "`{}` is not a runnable app (Cargo.toml not found; `cargo run` needs it)",
            root.display()
        );
    }

    Config::load_from(root)
        .with_context(|| format!("failed to load configuration from {}", root.display()))
}

/// Build the views root into its `dist` directory.
pub(crate) fn build_views(views_root: &Path) -> Result<BuildReport, SiteError> {
    let site = Site::load(views_root)?;
    site.build(&BuildOptions::default())
}

fn rebuild_views(views_root: &Path) {
    tracing::info!("views changed; rebuilding {}", views_root.display());

    match build_views(views_root) {
        Ok(report) => log_build(&report),
        Err(err) => tracing::error!("view build failed:\n{err}"),
    }
}

fn log_build(report: &BuildReport) {
    tracing::info!(
        "built {} pages and {} assets into {}",
        report.pages,
        report.assets,
        report.out.display()
    );
}

fn serve_url(bind: &str) -> String {
    format!("http://{bind}")
}

fn app_command(root: &Path) -> Command {
    let mut command = Command::new("cargo");
    command
        .arg("run")
        .current_dir(root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    command
}

async fn stop_child(child: &mut tokio::process::Child) {
    if let Err(err) = child.kill().await {
        tracing::debug!("application process already stopped: {err}");
    }
}
