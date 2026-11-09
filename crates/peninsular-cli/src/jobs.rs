//! `peninsular jobs` command.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

/// Run the dedicated worker binary (`cargo run --bin jobs`).
pub fn run(root: &Path) -> Result<()> {
    tracing::info!("starting background job worker");

    let mut child = Command::new("cargo")
        .arg("run")
        .arg("--bin")
        .arg("jobs")
        .current_dir(root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| "failed to spawn `cargo run --bin jobs`")?;

    let status = child
        .wait()
        .with_context(|| "failed to wait for worker process")?;

    if !status.success() {
        anyhow::bail!("worker exited with status {}", status.code().unwrap_or(-1));
    }

    Ok(())
}
