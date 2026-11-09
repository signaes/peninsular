//! Code generators for `peninsular generate`.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

/// Generate a controller file and update the controllers module.
pub fn controller(root: &Path, name: &str) -> Result<()> {
    let module_name = to_snake_case(name);
    let struct_name = to_pascal_case(name);
    let file_path = root
        .join("src/controllers")
        .join(format!("{module_name}.rs"));

    ensure_parent(&file_path)?;
    fs::write(
        &file_path,
        format!(
            r#"//! {struct_name} controller.

use axum::response::{{Html, IntoResponse, Response}};
use peninsular::{{Controller, ControllerContext, Error}};

/// RESTful controller for {struct_name}.
#[derive(Clone)]
pub struct {struct_name}Controller;

impl Controller for {struct_name}Controller {{
    fn base_path() -> &'static str {{
        "/{module_name}"
    }}

    async fn index(_ctx: ControllerContext) -> Result<Response, Error> {{
        Ok(Html(format!("<h1>{struct_name}</h1>")).into_response())
    }}
}}
"#
        ),
    )
    .with_context(|| format!("failed to write {}", file_path.display()))?;

    update_module_index(root, "src/controllers", &module_name)?;
    generate_controller_test(root, &module_name, &struct_name)?;

    Ok(())
}

fn generate_controller_test(root: &Path, module_name: &str, struct_name: &str) -> Result<()> {
    let test_path = root.join("tests/controllers").join(format!("{module_name}_test.rs"));
    ensure_parent(&test_path)?;

    fs::write(
        &test_path,
        format!(
            r#"//! Integration tests for {struct_name}Controller.

use peninsular::TestApp;

use {crate_name}::controllers::{module_name}::{struct_name}Controller;

#[tokio::test]
async fn index_returns_ok() {{
    let app = TestApp::new_in(".")
        .await
        .unwrap()
        .resource::<{struct_name}Controller>();

    let response = app.get("/{module_name}").await.unwrap();

    response.assert_ok().assert_contains("{struct_name}");
}}
"#,
            crate_name = crate_name(root)?
        ),
    )
    .with_context(|| format!("failed to write {}", test_path.display()))?;

    Ok(())
}

/// Generate a model file and update the models module.
pub fn model(root: &Path, name: &str) -> Result<()> {
    let module_name = to_snake_case(name);
    let struct_name = to_pascal_case(name);
    let table_name = pluralize(&module_name);
    let file_path = root.join("src/models").join(format!("{module_name}.rs"));

    ensure_parent(&file_path)?;
    fs::write(
        &file_path,
        format!(
            r#"//! {struct_name} model.

/// A {struct_name} record.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, peninsular::CrudModel)]
#[table = "{table_name}"]
pub struct {struct_name} {{
    /// Unique identifier.
    #[primary_key]
    pub id: i64,
}}
"#
        ),
    )
    .with_context(|| format!("failed to write {}", file_path.display()))?;

    update_module_index(root, "src/models", &module_name)?;
    generate_model_test(root, &module_name, &struct_name, &table_name)?;

    Ok(())
}

fn generate_model_test(
    root: &Path,
    module_name: &str,
    struct_name: &str,
    table_name: &str,
) -> Result<()> {
    let test_path = root.join("tests/models").join(format!("{module_name}_test.rs"));
    ensure_parent(&test_path)?;

    fs::write(
        &test_path,
        format!(
            r#"//! Integration tests for {struct_name}.

use {crate_name}::models::{module_name}::{struct_name};

#[test]
fn model_metadata_is_correct() {{
    assert_eq!({struct_name}::TABLE_NAME, "{table_name}");
    assert_eq!({struct_name}::PRIMARY_KEY, "id");
    assert_eq!({struct_name}::COLUMNS, &["id"]);
    assert_eq!({struct_name}::NON_PK_COLUMNS, &[] as &[&str]);
}}
"#,
            crate_name = crate_name(root)?
        ),
    )
    .with_context(|| format!("failed to write {}", test_path.display()))?;

    Ok(())
}

/// Generate empty migration files for SQLite and Postgres.
pub fn migration(root: &Path, name: &str) -> Result<()> {
    let prefix = next_migration_prefix(root)?;
    let base_name = to_snake_case(name);
    let file_name = format!("{prefix}_{base_name}.sql");

    for dialect in ["sqlite", "postgres"] {
        let dir = root.join("migrations").join(dialect);
        let path = dir.join(&file_name);
        ensure_parent(&path)?;
        fs::write(&path, "-- Add migration here.\n")
            .with_context(|| format!("failed to write {}", path.display()))?;
    }

    Ok(())
}

/// Generate a scaffold: model, controller, and migration stubs.
pub fn scaffold(root: &Path, name: &str) -> Result<()> {
    model(root, name)?;
    controller(root, name)?;
    migration(root, &format!("create_{}", to_snake_case(name)))?;

    Ok(())
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    Ok(())
}

fn update_module_index(root: &Path, module_dir: &str, new_module: &str) -> Result<()> {
    let index_path = root.join(module_dir).with_extension("rs");

    let mut contents = if index_path.exists() {
        fs::read_to_string(&index_path)
            .with_context(|| format!("failed to read {}", index_path.display()))?
    } else {
        format!("//! Application {}.\n\n", module_dir)
    };

    let declaration = format!("pub mod {new_module};");
    if !contents.contains(&declaration) {
        if !contents.ends_with('\n') {
            contents.push('\n');
        }
        contents.push_str(&declaration);
        contents.push('\n');
    }

    fs::write(&index_path, contents)
        .with_context(|| format!("failed to write {}", index_path.display()))?;

    Ok(())
}

fn next_migration_prefix(root: &Path) -> Result<String> {
    let mut max = 0u32;
    let dir = root.join("migrations/sqlite");

    if dir.exists() {
        for entry in
            fs::read_dir(&dir).with_context(|| format!("failed to read {}", dir.display()))?
        {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();

            if let Some(prefix) = name.split('_').next().and_then(|s| s.parse::<u32>().ok()) {
                max = max.max(prefix);
            }
        }
    }

    Ok(format!("{:03}", max + 1))
}

fn to_snake_case(name: &str) -> String {
    let mut result = String::new();

    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                result.push('_');
            }
            result.extend(ch.to_lowercase());
        } else {
            result.push(ch);
        }
    }

    result
}

fn to_pascal_case(name: &str) -> String {
    let mut result = String::new();
    let mut capitalize = true;

    for ch in name.chars() {
        if ch == '_' || ch == '-' {
            capitalize = true;
        } else if capitalize {
            result.extend(ch.to_uppercase());
            capitalize = false;
        } else {
            result.push(ch);
        }
    }

    result
}

fn crate_name(root: &Path) -> Result<String> {
    let path = root.join("Cargo.toml");
    let contents = fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;

    for line in contents.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=') {
                let name = value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();

                if !name.is_empty() {
                    return Ok(name);
                }
            }
        }
    }

    anyhow::bail!("could not find package name in {}", path.display())
}

fn pluralize(word: &str) -> String {
    if word.ends_with('s') {
        word.to_string()
    } else if word.ends_with('y')
        && word.len() > 1
        && !word.chars().nth(word.len() - 2).unwrap().is_vocalic()
    {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

trait CharExt {
    fn is_vocalic(&self) -> bool;
}

impl CharExt for char {
    fn is_vocalic(&self) -> bool {
        matches!(self.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_generates_file_and_updates_index() {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        controller(root.path(), "Posts").unwrap();

        assert!(root.path().join("src/controllers/posts.rs").exists());
        let index = fs::read_to_string(root.path().join("src/controllers.rs")).unwrap();
        assert!(index.contains("pub mod posts;"));
        assert!(root.path().join("tests/controllers/posts_test.rs").exists());
    }

    #[test]
    fn model_generates_file_and_updates_index() {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        model(root.path(), "Post").unwrap();

        assert!(root.path().join("src/models/post.rs").exists());
        let index = fs::read_to_string(root.path().join("src/models.rs")).unwrap();
        assert!(index.contains("pub mod post;"));
        assert!(root.path().join("tests/models/post_test.rs").exists());
    }

    #[test]
    fn migration_generates_sqlite_and_postgres_files() {
        let root = tempfile::tempdir().unwrap();

        migration(root.path(), "create_posts").unwrap();

        let files: Vec<_> = fs::read_dir(root.path().join("migrations/sqlite"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0].starts_with("001_create_posts"));
        assert!(
            root.path()
                .join("migrations/postgres")
                .join(&files[0])
                .exists()
        );
    }

    #[test]
    fn next_migration_prefix_increments_existing() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("migrations/sqlite")).unwrap();
        fs::write(root.path().join("migrations/sqlite/005_old.sql"), "").unwrap();

        let prefix = next_migration_prefix(root.path()).unwrap();

        assert_eq!(prefix, "006");
    }

    #[test]
    fn snake_and_pascal_case_helpers() {
        assert_eq!(to_snake_case("BlogPost"), "blog_post");
        assert_eq!(to_pascal_case("blog_post"), "BlogPost");
    }

    #[test]
    fn pluralize_simple_words() {
        assert_eq!(pluralize("post"), "posts");
        assert_eq!(pluralize("category"), "categories");
        assert_eq!(pluralize("posts"), "posts");
    }
}
