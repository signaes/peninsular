//! `peninsular new` command.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

mod templates;

use templates::*;

const PENINSULAR_PATH: &str = env!("CARGO_MANIFEST_DIR");

/// Scaffold a new Peninsular application in `<root>/<name>`.
pub fn run(name: &str) -> Result<()> {
    let root = std::env::current_dir().context("failed to determine current directory")?;
    let project_root = root.join(name);

    if project_root.exists() {
        anyhow::bail!("directory `{}` already exists", project_root.display());
    }

    fs::create_dir_all(&project_root)
        .with_context(|| format!("failed to create {}", project_root.display()))?;

    let peninsular_path = Path::new(PENINSULAR_PATH)
        .join("..")
        .join("peninsular")
        .canonicalize()
        .context("failed to locate peninsular crate")?;

    write_file(
        &project_root,
        "Cargo.toml",
        &cargo_toml(name, &peninsular_path, &project_root),
    )?;
    write_file(&project_root, "Peninsular.toml", &peninsular_toml(name))?;
    write_file(&project_root, ".gitignore", gitignore())?;
    write_file(&project_root, "src/main.rs", &main_rs(name))?;
    write_file(&project_root, "src/lib.rs", lib_rs())?;
    write_file(&project_root, "src/controllers.rs", controllers_rs())?;
    write_file(&project_root, "src/models.rs", models_rs())?;
    write_file(&project_root, "src/views.rs", views_rs())?;
    write_file(&project_root, "src/jobs.rs", jobs_rs())?;
    write_file(&project_root, "src/bin/jobs.rs", &bin_jobs_rs(name))?;
    write_file(&project_root, "app/views/insular.json", insular_json())?;
    write_file(
        &project_root,
        "app/views/layouts/application.html",
        layout_html(),
    )?;
    write_file(&project_root, "app/views/pages/index.html", index_html())?;
    write_file(&project_root, "migrations/sqlite/.gitkeep", "")?;
    write_file(&project_root, "migrations/postgres/.gitkeep", "")?;
    write_file(&project_root, "tests/controllers/.gitkeep", "")?;
    write_file(&project_root, "tests/jobs/.gitkeep", "")?;
    write_file(&project_root, "tests/models/.gitkeep", "")?;
    write_file(&project_root, "tests/integration/.gitkeep", "")?;

    tracing::info!(
        "created {}. Run `cd {} && cargo run` to start.",
        project_root.display(),
        name
    );

    Ok(())
}

fn write_file(root: &Path, relative: &str, content: &str) -> Result<()> {
    let path = root.join(relative);

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    fs::write(&path, content).with_context(|| format!("failed to write {}", path.display()))?;

    Ok(())
}

fn cargo_toml(name: &str, peninsular_path: &Path, project_root: &Path) -> String {
    let peninsular_workspace = peninsular_path
        .parent()
        .and_then(|p| p.parent())
        .expect("peninsular path should be <workspace>/crates/peninsular");

    let mrk = relative_path(project_root, &peninsular_workspace.join("../mrk"));
    let mrk_components = relative_path(
        project_root,
        &peninsular_workspace.join("../mrk-components"),
    );
    let mrk_css = relative_path(project_root, &peninsular_workspace.join("../mrk-css"));

    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"

[dependencies]
peninsular = {{ path = "{}" }}
axum = {{ version = "0.8" }}
sqlx = {{ version = "0.8", default-features = false, features = ["runtime-tokio-rustls", "macros", "sqlite", "postgres", "migrate", "uuid", "chrono"] }}
serde = {{ version = "1.0", features = ["derive"] }}
serde_json = {{ version = "1.0" }}
chrono = {{ version = "0.4", features = ["serde"] }}
tokio = {{ version = "1.40", features = ["full"] }}
tracing-subscriber = {{ version = "0.3" }}

[patch.crates-io]
mrk = {{ path = "{}" }}
mrk-components = {{ path = "{}" }}
mrk-css = {{ path = "{}" }}
"#,
        relative_path(project_root, peninsular_path).display(),
        mrk.display(),
        mrk_components.display(),
        mrk_css.display(),
    )
}

fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from = from.canonicalize().unwrap_or_else(|_| from.to_path_buf());
    let to = to.canonicalize().unwrap_or_else(|_| to.to_path_buf());

    let mut from_components = from.components().peekable();
    let mut to_components = to.components().peekable();

    while from_components.peek() == to_components.peek() {
        if from_components.peek().is_none() {
            break;
        }
        from_components.next();
        to_components.next();
    }

    let mut result = PathBuf::new();
    for _ in from_components {
        result.push("..");
    }
    for component in to_components {
        result.push(component.as_os_str());
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_project_files() {
        let root = tempfile::tempdir().unwrap();
        std::env::set_current_dir(root.path()).unwrap();

        run("my_app").unwrap();

        let project = root.path().join("my_app");
        assert!(project.join("Cargo.toml").exists());
        assert!(project.join("Peninsular.toml").exists());
        assert!(project.join("src/main.rs").exists());
        assert!(project.join("src/views.rs").exists());
        assert!(project.join("src/jobs.rs").exists());
        assert!(project.join("src/bin/jobs.rs").exists());
        assert!(project.join("app/views/layouts/application.html").exists());
        assert!(project.join("migrations/sqlite/.gitkeep").exists());
        assert!(project.join("tests/controllers/.gitkeep").exists());
        assert!(project.join("tests/jobs/.gitkeep").exists());
        assert!(project.join("tests/models/.gitkeep").exists());
        assert!(project.join("tests/integration/.gitkeep").exists());
    }
}
