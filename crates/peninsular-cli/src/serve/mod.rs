//! `peninsular serve` production entry.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use peninsular::Config;

#[cfg(test)]
mod tests;

/// Run the application in production.
///
/// Loads the config, applies migrations, and starts the app from a release
/// build (the already-built release binary when present, otherwise
/// `cargo run --release`). There is no view build, no watcher, and no reload.
/// Returns the application's exit code.
pub async fn run(root: &Path) -> Result<i32> {
    let config = load_config(root)?;
    crate::migrate::run_in(root, config.clone()).await?;

    let mut child = tokio::process::Command::from(release_command(root))
        .spawn()
        .context("failed to spawn release application")?;

    tracing::info!("serving at http://{}", config.bind);

    tokio::select! {
        biased;
        _ = tokio::signal::ctrl_c() => {
            stop_child(&mut child).await;
            Ok(0)
        }
        status = child.wait() => {
            let status = status.context("failed to wait for application process")?;
            Ok(status.code().unwrap_or(0))
        }
    }
}

/// Load the application config, requiring a Peninsular app and a Cargo manifest.
pub(crate) fn load_config(root: &Path) -> Result<Config> {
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

/// Build the production command: the built release binary when present,
/// otherwise `cargo run --release`.
pub(crate) fn release_command(root: &Path) -> Command {
    release_command_in(root, &target_dir(root))
}

fn release_command_in(root: &Path, target_dir: &Path) -> Command {
    if let Some(binary) = built_release_binary(root, target_dir) {
        return binary_command(root, binary);
    }

    cargo_command(root, &["run", "--release"])
}

fn built_release_binary(root: &Path, target_dir: &Path) -> Option<PathBuf> {
    let name = package_name(root)?;
    let candidate = target_dir.join("release").join(&name);

    candidate.is_file().then_some(candidate)
}

fn package_name(root: &Path) -> Option<String> {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let value: toml::Value = toml::from_str(&manifest).ok()?;
    value
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_string)
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"))
}

fn binary_command(root: &Path, binary: PathBuf) -> Command {
    let mut command = Command::new(binary);
    configure_command(&mut command, root);
    command
}

fn cargo_command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command.args(args);
    configure_command(&mut command, root);
    command
}

fn configure_command(command: &mut Command, root: &Path) {
    command
        .current_dir(root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
}

async fn stop_child(child: &mut tokio::process::Child) {
    if let Err(err) = child.kill().await {
        tracing::debug!("application process already stopped: {err}");
    }
}
