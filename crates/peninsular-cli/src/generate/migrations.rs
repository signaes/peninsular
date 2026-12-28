//! Migration generator.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::generate::util::{ensure_parent, to_snake_case};

/// Shared set of fields used by generated migrations.
struct GeneratedFields {
    title: &'static str,
    body: &'static str,
    created_at: &'static str,
    updated_at: &'static str,
}

const DEFAULT_FIELDS: GeneratedFields = GeneratedFields {
    title: "title",
    body: "body",
    created_at: "created_at",
    updated_at: "updated_at",
};

/// Generate a SQLite migration file.
pub fn migration(root: &Path, name: &str) -> Result<()> {
    let prefix = next_migration_prefix(root)?;
    let base_name = to_snake_case(name);
    let file_name = format!("{prefix}_{base_name}.sql");
    let path = root.join("migrations/sqlite").join(&file_name);

    ensure_parent(&path)?;
    fs::write(&path, "-- Add migration here.\n")
        .with_context(|| format!("failed to write {}", path.display()))?;

    Ok(())
}

/// Generate a CREATE TABLE migration for a scaffold.
pub fn create_table_migration(root: &Path, module_name: &str, table_name: &str) -> Result<()> {
    let prefix = next_migration_prefix(root)?;
    let file_name = format!("{prefix}_create_{module_name}.sql");
    let fields = DEFAULT_FIELDS;

    let sqlite_sql = format!(
        r#"CREATE TABLE {table_name} (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    {title} TEXT NOT NULL,
    {body} TEXT NOT NULL,
    {created_at} TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    {updated_at} TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
"#,
        title = fields.title,
        body = fields.body,
        created_at = fields.created_at,
        updated_at = fields.updated_at,
    );

    let sqlite_path = root.join("migrations/sqlite").join(&file_name);
    ensure_parent(&sqlite_path)?;
    fs::write(&sqlite_path, sqlite_sql)
        .with_context(|| format!("failed to write {}", sqlite_path.display()))?;

    Ok(())
}

/// Return the next three-digit migration prefix for the given project root.
pub fn next_migration_prefix(root: &Path) -> Result<String> {
    let mut max = 0u32;
    let dir = root.join("migrations/sqlite");

    if !dir.exists() {
        return Ok(format!("{:03}", max + 1));
    }

    for entry in fs::read_dir(&dir).with_context(|| format!("failed to read {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if let Some(prefix) = name.split('_').next().and_then(|s| s.parse::<u32>().ok()) {
            max = max.max(prefix);
        }
    }

    Ok(format!("{:03}", max + 1))
}
