//! Code generators for `peninsular generate`.

mod controllers;
mod jobs;
mod migrations;
mod models;
mod util;
mod views;

pub use controllers::controller;
pub use jobs::job;
pub use migrations::migration;
pub use models::model;

use std::path::Path;

use anyhow::Result;

/// Generate a scaffold: model, controller, migration with CREATE TABLE, and views.
pub fn scaffold(root: &Path, name: &str) -> Result<()> {
    let singular_module = util::to_snake_case(name);
    let module_name = util::pluralize(&singular_module);
    let table_name = module_name.clone();

    model(root, name)?;
    controller(root, name)?;
    migrations::create_table_migration(root, &singular_module, &table_name)?;
    views::generate_scaffold_views(root, &module_name)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scaffold_root() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn controller_generates_file_and_updates_index() {
        let root = scaffold_root();

        controller(root.path(), "Posts").unwrap();

        assert!(root.path().join("src/controllers/posts.rs").exists());
        let index = fs::read_to_string(root.path().join("src/controllers.rs")).unwrap();
        assert!(index.contains("pub mod posts;"));
        assert!(root.path().join("tests/controllers/posts_test.rs").exists());
    }

    #[test]
    fn model_generates_file_and_updates_index() {
        let root = scaffold_root();

        model(root.path(), "Post").unwrap();

        assert!(root.path().join("src/models/post.rs").exists());
        let index = fs::read_to_string(root.path().join("src/models.rs")).unwrap();
        assert!(index.contains("pub mod post;"));
        assert!(root.path().join("tests/models/post_test.rs").exists());
    }

    #[test]
    fn migration_generates_sqlite_file_only() {
        let root = tempfile::tempdir().unwrap();

        migration(root.path(), "create_posts").unwrap();

        let files: Vec<_> = fs::read_dir(root.path().join("migrations/sqlite"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0].starts_with("001_create_posts"));
        assert!(!root.path().join("migrations/postgres").exists());
    }

    #[test]
    fn scaffold_generates_model_controller_migration_and_views() {
        let root = scaffold_root();

        scaffold(root.path(), "Post").unwrap();

        assert!(root.path().join("src/models/post.rs").exists());
        assert!(root.path().join("src/controllers/posts.rs").exists());

        let sqlite_migrations: Vec<_> = fs::read_dir(root.path().join("migrations/sqlite"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(sqlite_migrations.iter().any(|f| f.contains("create_post")));

        let sqlite_sql = fs::read_to_string(
            root.path()
                .join("migrations/sqlite")
                .join(&sqlite_migrations[0]),
        )
        .unwrap();
        assert!(sqlite_sql.contains("CREATE TABLE posts"));

        assert!(!root.path().join("migrations/postgres").exists());
        assert!(root.path().join("app/views/posts/index.html").exists());
        assert!(root.path().join("app/views/posts/show.html").exists());
        assert!(root.path().join("app/views/posts/new.html").exists());
        assert!(root.path().join("app/views/posts/edit.html").exists());

        let new_view = fs::read_to_string(root.path().join("app/views/posts/new.html")).unwrap();
        assert!(new_view.contains(r#"value="{{ csrf_token() }}""#));
        assert!(new_view.contains(r#":if="csrf_token()""#));

        let edit_view = fs::read_to_string(root.path().join("app/views/posts/edit.html")).unwrap();
        assert!(edit_view.contains(r#"value="{{ csrf_token() }}""#));
        assert!(edit_view.contains(r#":if="csrf_token()""#));
    }

    #[test]
    fn next_migration_prefix_increments_existing() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("migrations/sqlite")).unwrap();
        fs::write(root.path().join("migrations/sqlite/005_old.sql"), "").unwrap();

        let prefix = migrations::next_migration_prefix(root.path()).unwrap();

        assert_eq!(prefix, "006");
    }

    #[test]
    fn snake_and_pascal_case_helpers() {
        assert_eq!(util::to_snake_case("BlogPost"), "blog_post");
        assert_eq!(util::to_pascal_case("blog_post"), "BlogPost");
    }

    #[test]
    fn pluralize_simple_words() {
        assert_eq!(util::pluralize("post"), "posts");
        assert_eq!(util::pluralize("category"), "categories");
        assert_eq!(util::pluralize("posts"), "posts");
    }
}
