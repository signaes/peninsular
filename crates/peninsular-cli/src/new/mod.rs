//! `peninsular new` command.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

mod templates;

use templates::*;

const PENINSULAR_VERSION: &str = env!("CARGO_PKG_VERSION");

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
    let mut files: Vec<(String, String)> = vec![
        ("Cargo.toml".to_string(), cargo_toml(name)),
        ("Peninsular.toml".to_string(), peninsular_toml(name)),
        ("src/main.rs".to_string(), main_rs(name)),
        ("src/lib.rs".to_string(), lib_rs().to_string()),
        (
            "src/controllers.rs".to_string(),
            controllers_rs().to_string(),
        ),
        ("src/models.rs".to_string(), models_rs().to_string()),
        ("src/views.rs".to_string(), views_rs().to_string()),
        ("src/jobs.rs".to_string(), jobs_rs().to_string()),
        ("src/bin/jobs.rs".to_string(), bin_jobs_rs(name)),
        ("src/seeds.rs".to_string(), seeds_rs().to_string()),
        ("src/bin/seed.rs".to_string(), bin_seed_rs(name)),
        (
            "app/views/insular.json".to_string(),
            insular_json().to_string(),
        ),
        (
            "app/views/layouts/application.html".to_string(),
            layout_html().to_string(),
        ),
        (
            "app/views/pages/index.html".to_string(),
            index_html().to_string(),
        ),
        ("migrations/sqlite/.gitkeep".to_string(), String::new()),
        ("tests/controllers/.gitkeep".to_string(), String::new()),
        ("tests/jobs/.gitkeep".to_string(), String::new()),
        ("tests/models/.gitkeep".to_string(), String::new()),
        ("tests/integration/.gitkeep".to_string(), String::new()),
    ];

    for skill in crate::skills::SKILLS {
        files.push((crate::skills::destination(&skill), skill.source.to_string()));
    }

    if preserve_existing {
        merge_gitignore(project_root)?;
    } else {
        write_file(project_root, ".gitignore", gitignore())?;
    }

    for (relative, content) in files {
        let path = project_root.join(&relative);
        if preserve_existing && path.exists() {
            tracing::info!("keeping existing {}", path.display());
            continue;
        }
        write_file(project_root, &relative, &content)?;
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

fn cargo_toml(name: &str) -> String {
    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
default-run = "{name}"

[dependencies]
peninsular = "{PENINSULAR_VERSION}"
axum = {{ version = "0.8" }}
sqlx = {{ version = "0.8", default-features = false, features = ["macros", "sqlite", "chrono"] }}
serde = {{ version = "1.0", features = ["derive"] }}
serde_json = {{ version = "1.0" }}
chrono = {{ version = "0.4", features = ["serde"] }}
tokio = {{ version = "1.40", features = ["macros", "rt-multi-thread"] }}
tracing-subscriber = {{ version = "0.3" }}
"#,
    )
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
        assert!(project.join("src/seeds.rs").exists());
        assert!(project.join("src/bin/seed.rs").exists());

        let seeds = fs::read_to_string(project.join("src/seeds.rs")).unwrap();
        assert!(seeds.contains("pub async fn run"));
        assert!(seeds.contains("SeedReport"));
        assert!(seeds.contains("SeedError"));
        let seed_bin = fs::read_to_string(project.join("src/bin/seed.rs")).unwrap();
        assert!(seed_bin.contains("Config::load_from"));
        assert!(seed_bin.contains("run_migrations"));
        assert!(seed_bin.contains("seeds::run"));
        assert!(seed_bin.contains("println!"));
        assert!(project.join("app/views/layouts/application.html").exists());
        assert!(project.join("migrations/sqlite/.gitkeep").exists());
        assert!(!project.join("migrations/postgres").exists());
        assert!(project.join("tests/controllers/.gitkeep").exists());

        let manifest = fs::read_to_string(project.join("Cargo.toml")).unwrap();
        assert!(manifest.contains(&format!("peninsular = \"{PENINSULAR_VERSION}\"")));
        assert!(!manifest.contains("path ="));
        assert!(!manifest.contains("postgres"));
        assert!(project.join("tests/jobs/.gitkeep").exists());
        assert!(project.join("tests/models/.gitkeep").exists());
        assert!(project.join("tests/integration/.gitkeep").exists());
        for skill in crate::skills::SKILLS {
            let path = project.join(crate::skills::destination(&skill));
            assert_eq!(fs::read_to_string(path).unwrap(), skill.source);
        }
        let lib = fs::read_to_string(project.join("src/lib.rs")).unwrap();
        assert!(lib.contains(".agents/skills/"));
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
        assert!(root.path().join("src/seeds.rs").exists());
        assert!(root.path().join("src/bin/seed.rs").exists());
        assert!(root.path().join("app/views/pages/index.html").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("dist/index.html")).unwrap(),
            "site"
        );
        let gitignore = fs::read_to_string(root.path().join(".gitignore")).unwrap();
        assert!(gitignore.starts_with("dist/\n"));
        assert!(gitignore.contains("/target\n"));
        for skill in crate::skills::SKILLS {
            let path = root.path().join(crate::skills::destination(&skill));
            assert_eq!(fs::read_to_string(path).unwrap(), skill.source);
        }
    }

    #[test]
    fn convert_keeps_existing_seed_files() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("insular.json"), "{}").unwrap();
        fs::create_dir_all(root.path().join("src/bin")).unwrap();
        fs::write(root.path().join("src/seeds.rs"), "// custom seed hook\n").unwrap();
        fs::write(
            root.path().join("src/bin/seed.rs"),
            "// custom seed binary\n",
        )
        .unwrap();

        convert(root.path(), Some("arabe")).unwrap();

        assert_eq!(
            fs::read_to_string(root.path().join("src/seeds.rs")).unwrap(),
            "// custom seed hook\n"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("src/bin/seed.rs")).unwrap(),
            "// custom seed binary\n"
        );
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
