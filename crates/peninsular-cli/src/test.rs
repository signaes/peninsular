//! `peninsular test` command.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

/// Run the application test suite with optional coverage or watch mode.
pub fn run(
    root: &Path,
    name: Option<&str>,
    coverage: bool,
    watch: bool,
    open: bool,
) -> Result<()> {
    if coverage && watch {
        bail!("--coverage and --watch cannot be used together");
    }

    if coverage {
        run_coverage(root, name, open)
    } else if watch {
        run_watch(root, name)
    } else {
        run_tests(root, name)
    }
}

fn run_tests(root: &Path, name: Option<&str>) -> Result<()> {
    let mut cmd = Command::new("cargo");
    cmd.arg("test").current_dir(root);

    if let Some(name) = name {
        cmd.arg(name);
    }

    let status = cmd.status().context("failed to run `cargo test`")?;

    if !status.success() {
        anyhow::bail!("`cargo test` failed");
    }

    Ok(())
}

fn run_coverage(root: &Path, name: Option<&str>, open: bool) -> Result<()> {
    ensure_binary("cargo-llvm-cov", "cargo install cargo-llvm-cov")?;

    let mut cmd = Command::new("cargo");
    cmd.arg("llvm-cov")
        .arg("--html")
        .arg("--workspace")
        .arg("--ignore-filename-regex")
        .arg(r"crates/peninsular|crates/peninsular-macros|crates/peninsular-cli")
        .current_dir(root);

    if let Some(name) = name {
        cmd.arg(name);
    }

    let status = cmd.status().context("failed to run `cargo llvm-cov`")?;

    if !status.success() {
        anyhow::bail!("`cargo llvm-cov` failed");
    }

    if open {
        let report = root.join("target/llvm-cov/html/index.html");
        open_html(&report)?;
    } else {
        tracing::info!(
            "coverage report written to {}",
            root.join("target/llvm-cov/html/index.html").display()
        );
    }

    Ok(())
}

fn run_watch(root: &Path, name: Option<&str>) -> Result<()> {
    ensure_binary("cargo-watch", "cargo install cargo-watch")?;

    let mut cmd = Command::new("cargo");
    cmd.arg("watch")
        .arg("-x")
        .arg(match name {
            Some(name) => format!("test {name}"),
            None => "test".to_string(),
        })
        .current_dir(root);

    let status = cmd.status().context("failed to run `cargo watch`")?;

    if !status.success() {
        anyhow::bail!("`cargo watch` failed");
    }

    Ok(())
}

fn ensure_binary(binary: &str, install_hint: &str) -> Result<()> {
    let found = Command::new("which")
        .arg(binary)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    if !found {
        anyhow::bail!(
            "`{binary}` was not found. Install it with `{install_hint}` and try again."
        );
    }

    Ok(())
}

fn open_html(path: &Path) -> Result<()> {
    let status = if cfg!(target_os = "macos") {
        Command::new("open").arg(path).status()
    } else if cfg!(target_os = "linux") {
        Command::new("xdg-open").arg(path).status()
    } else {
        anyhow::bail!("automatically opening the coverage report is not supported on this platform");
    };

    status.context("failed to open coverage report")?;

    Ok(())
}
