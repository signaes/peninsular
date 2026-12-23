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
    run_in(&root, name)
}

fn run_in(root: &Path, name: &str) -> Result<()> {
    let project_root = root.join(name);

    if project_root.exists() {
        anyhow::bail!("directory `{}` already exists", project_root.display());
    }

    fs::create_dir_all(&project_root)
        .with_context(|| format!("failed to create {}", project_root.display()))?;

    scaffold(&project_root, name, false)?;

    tracing::info!(
        "created {}. Run `cd {} && cargo run` to start.",
        project_root.display(),
        name
    );

    Ok(())
}

/// Convert an existing insular site repository in place.
pub fn convert(root: &Path, name: Option<&str>) -> Result<()> {
    if !root.join("insular.json").is_file() {
        anyhow::bail!(
            "`{}` does not look like an insular repository (insular.json not found)",
            root.display()
        );
    }
    if root.join("Peninsular.toml").exists() {
        anyhow::bail!(
            "`{}` is already a Peninsular app (Peninsular.toml exists)",
            root.display()
        );
    }

    let name = match name {
        Some(name) => name.to_string(),
        None => root
            .file_name()
            .and_then(|part| part.to_str())
            .filter(|part| !part.is_empty())
            .context("cannot derive application name from directory; pass --name")?
            .to_string(),
    };

    scaffold(root, &name, true)?;

    tracing::info!("converted {} into Peninsular app `{name}`.", root.display());
    Ok(())
}

fn scaffold(project_root: &Path, name: &str, preserve_existing: bool) -> Result<()> {
    let peninsular_path = Path::new(PENINSULAR_PATH)
        .join("..")
        .join("peninsular")
        .canonicalize()
        .context("failed to locate peninsular crate")?;
    let workspace_root = peninsular_path
        .parent()
        .and_then(|path| path.parent())
        .context("peninsular crate is not inside a workspace")?;

    let files: [(&str, String); 18] = [
        (
            "Cargo.toml",
            cargo_toml(name, &peninsular_path, workspace_root, project_root),
        ),
        ("Peninsular.toml", peninsular_toml(name)),
        ("src/main.rs", main_rs(name)),
        ("src/lib.rs", lib_rs().to_string()),
        ("src/controllers.rs", controllers_rs().to_string()),
        ("src/models.rs", models_rs().to_string()),
        ("src/views.rs", views_rs().to_string()),
        ("src/jobs.rs", jobs_rs().to_string()),
        ("src/bin/jobs.rs", bin_jobs_rs(name)),
        ("app/views/insular.json", insular_json().to_string()),
        (
            "app/views/layouts/application.html",
            layout_html().to_string(),
        ),
        ("app/views/pages/index.html", index_html().to_string()),
        ("migrations/sqlite/.gitkeep", String::new()),
        ("migrations/postgres/.gitkeep", String::new()),
        ("tests/controllers/.gitkeep", String::new()),
        ("tests/jobs/.gitkeep", String::new()),
        ("tests/models/.gitkeep", String::new()),
        ("tests/integration/.gitkeep", String::new()),
    ];

    if preserve_existing {
        merge_gitignore(project_root)?;
    } else {
        write_file(project_root, ".gitignore", gitignore())?;
    }

    for (relative, content) in files {
        let path = project_root.join(relative);
        if preserve_existing && path.exists() {
            tracing::info!("keeping existing {}", path.display());
            continue;
        }
        write_file(project_root, relative, &content)?;
    }

    Ok(())
}

fn merge_gitignore(project_root: &Path) -> Result<()> {
    let path = project_root.join(".gitignore");
    let existing = if path.exists() {
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?
    } else {
        String::new()
    };
    let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();
    for entry in gitignore().lines() {
        if !lines.iter().any(|line| line == entry) {
            lines.push(entry.to_string());
        }
    }
    let mut content = lines.join("\n");
    if !content.ends_with('\n') {
        content.push('\n');
    }
    fs::write(&path, content).with_context(|| format!("failed to write {}", path.display()))?;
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

fn cargo_toml(
    name: &str,
    peninsular_path: &Path,
    workspace_root: &Path,
    project_root: &Path,
) -> String {
    let mrk = relative_path(project_root, &workspace_root.join("../mrk"));
    let mrk_components = relative_path(project_root, &workspace_root.join("../mrk-components"));
    let mrk_css = relative_path(project_root, &workspace_root.join("../mrk-css"));

    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
default-run = "{name}"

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

        run_in(root.path(), "my_app").unwrap();
        assert!(run_in(root.path(), "my_app").is_err());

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

    #[test]
    fn convert_scaffolds_existing_insular_repo() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("insular.json"), "{}").unwrap();
        fs::create_dir_all(root.path().join("dist")).unwrap();
        fs::write(root.path().join("dist/index.html"), "site").unwrap();
        fs::write(root.path().join(".gitignore"), "dist/\n").unwrap();

        convert(root.path(), Some("arabe")).unwrap();

        assert!(root.path().join("Cargo.toml").exists());
        assert!(root.path().join("Peninsular.toml").exists());
        assert!(root.path().join("src/main.rs").exists());
        assert!(root.path().join("app/views/pages/index.html").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("dist/index.html")).unwrap(),
            "site"
        );
        let gitignore = fs::read_to_string(root.path().join(".gitignore")).unwrap();
        assert!(gitignore.starts_with("dist/\n"));
        assert!(gitignore.contains("/target\n"));
    }

    #[test]
    fn convert_rejects_non_insular_directory() {
        let root = tempfile::tempdir().unwrap();
        assert!(convert(root.path(), Some("x")).is_err());
        assert!(!root.path().join("Cargo.toml").exists());
    }

    #[test]
    fn convert_refuses_existing_peninsular_app() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("insular.json"), "{}").unwrap();
        fs::write(root.path().join("Peninsular.toml"), "existing").unwrap();
        assert!(convert(root.path(), Some("x")).is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("Peninsular.toml")).unwrap(),
            "existing"
        );
    }
}
