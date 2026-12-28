//! `peninsular dev` development server loop.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use insular::BuildReport;
use insular::dev::{BuildEvent, DevOptions};

mod stamp;

#[cfg(test)]
mod tests;

/// Run the development server loop.
///
/// Loads the config, applies migrations, performs the fail-fast initial view
/// build through `insular::dev::watch`, starts the app with `cargo run`, and
/// pumps the in-process rebuild events, touching `dist/.reload` after every
/// build outcome so the app's dev reload endpoint notifies the browser.
/// Returns the application's exit code.
pub async fn run(root: &Path) -> Result<i32> {
    let config = crate::serve::load_config(root)?;
    crate::migrate::run_in(root, config.clone()).await?;

    let mut watch = match insular::dev::watch(&config.views_root, DevOptions::default()).await {
        Ok(watch) => watch,
        Err(err) => {
            tracing::error!("view build failed:\n{err}");
            return Ok(1);
        }
    };
    log_build(watch.initial_report());
    let mut reload_counter = 0;
    touch_reload(&config.views_root, &mut reload_counter);

    let mut child = tokio::process::Command::from(app_command(root))
        .spawn()
        .context("failed to spawn `cargo run`")?;

    tracing::info!("serving at http://{}", config.bind);

    let mut watch_open = true;

    loop {
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                watch.shutdown().await;
                stop_child(&mut child).await;
                return Ok(0);
            }
            status = child.wait() => {
                watch.shutdown().await;
                let status = status.context("failed to wait for application process")?;
                return Ok(status.code().unwrap_or(0));
            }
            event = watch.recv(), if watch_open => {
                match event {
                    Some(event) => record_event(event, &config.views_root, &mut reload_counter),
                    None => {
                        tracing::warn!("view watcher stopped");
                        watch_open = false;
                    }
                }
            }
        }
    }
}

/// Print one rebuild outcome and bump the reload stamp for it.
fn record_event(event: BuildEvent, views_root: &Path, counter: &mut u64) {
    match event {
        BuildEvent::Built(report) => log_build(&report),
        BuildEvent::Failed(failure) => tracing::error!("view build failed:\n{failure}"),
    }

    touch_reload(views_root, counter);
}

fn log_build(report: &BuildReport) {
    tracing::info!(
        "built {} pages and {} assets into {}",
        report.pages,
        report.assets,
        report.out.display()
    );
}

fn touch_reload(views_root: &Path, counter: &mut u64) {
    if let Err(err) = stamp::touch_reload(views_root, counter) {
        tracing::warn!("failed to write {}: {err}", stamp::RELOAD_STAMP);
    }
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
