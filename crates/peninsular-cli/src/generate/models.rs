//! Model generator.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::generate::util::{
    crate_name, ensure_parent, pluralize, to_pascal_case, to_snake_case, update_module_index,
};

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

use chrono::{{DateTime, Utc}};

/// A {struct_name} record.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, peninsular::CrudModel)]
#[table = "{table_name}"]
pub struct {struct_name} {{
    /// Unique identifier.
    #[primary_key]
    pub id: i64,

    /// Display title.
    pub title: String,

    /// Body content.
    pub body: String,

    /// Creation timestamp.
    pub created_at: DateTime<Utc>,

    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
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
    let test_path = root
        .join("tests/models")
        .join(format!("{module_name}_test.rs"));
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
    assert_eq!({struct_name}::COLUMNS, &["id", "title", "body", "created_at", "updated_at"]);
    assert_eq!({struct_name}::NON_PK_COLUMNS, &["title", "body", "created_at", "updated_at"]);
}}
"#,
            crate_name = crate_name(root)?
        ),
    )
    .with_context(|| format!("failed to write {}", test_path.display()))?;

    Ok(())
}
