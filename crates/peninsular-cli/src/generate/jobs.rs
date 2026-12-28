//! Job generator.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::generate::util::{
    crate_name, ensure_parent, to_pascal_case, to_snake_case, update_module_index,
};

/// Generate a job file and wire it into the job registry.
pub fn job(root: &Path, name: &str) -> Result<()> {
    let module_name = to_snake_case(name);
    let struct_name = to_pascal_case(name);
    let file_path = root.join("src/jobs").join(format!("{module_name}.rs"));

    ensure_parent(&file_path)?;
    fs::write(&file_path, job_source(&struct_name))
        .with_context(|| format!("failed to write {}", file_path.display()))?;

    update_module_index(root, "src/jobs", &module_name)?;
    register_in_registry(root, &module_name, &struct_name)?;
    generate_job_test(root, &module_name, &struct_name)?;

    Ok(())
}

fn job_source(struct_name: &str) -> String {
    format!(
        r#"//! {struct_name} background job.

use peninsular::Job;
use peninsular::jobs::{{Perform, JobError}};

/// A {struct_name} job.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Job)]
#[job(queue = "default", max_attempts = 5)]
pub struct {struct_name} {{
    // TODO: add job fields.
}}

impl Perform for {struct_name} {{
    async fn perform(self) -> Result<(), JobError> {{
        // TODO: implement the job.
        Ok(())
    }}
}}
"#
    )
}

/// Insert the job import and `registry.register::<StructName>();` into `src/jobs.rs`.
fn register_in_registry(root: &Path, module_name: &str, struct_name: &str) -> Result<()> {
    let index_path = root.join("src/jobs.rs");

    let mut contents = fs::read_to_string(&index_path)
        .with_context(|| format!("failed to read {}", index_path.display()))?;

    add_job_import(&mut contents, module_name, struct_name);

    let registration = format!("    registry.register::<{struct_name}>();");
    if contents.contains(&registration) {
        return Ok(());
    }

    let fn_pos = contents
        .find("fn register_all")
        .ok_or_else(|| anyhow::anyhow!("src/jobs.rs is missing the register_all function"))?;

    let body_start = contents[fn_pos..]
        .find('{')
        .ok_or_else(|| anyhow::anyhow!("register_all is missing an opening brace"))?
        + fn_pos;

    let mut brace_depth = 0;
    let mut body_end = None;
    for (i, ch) in contents[body_start..].char_indices() {
        match ch {
            '{' => brace_depth += 1,
            '}' => {
                brace_depth -= 1;
                if brace_depth == 0 {
                    body_end = Some(body_start + i);
                    break;
                }
            }
            _ => {}
        }
    }

    let body_end = body_end.ok_or_else(|| anyhow::anyhow!("register_all has unbalanced braces"))?;

    if body_end == body_start + 1 {
        contents.insert_str(body_start + 1, &format!("\n{registration}\n"));
    } else {
        contents.insert_str(body_end, &format!("{registration}\n"));
    }

    // Remove the placeholder parameter if it is still present.
    contents = contents.replace(
        "fn register_all(_registry: &mut JobRegistry)",
        "fn register_all(registry: &mut JobRegistry)",
    );

    fs::write(&index_path, contents)
        .with_context(|| format!("failed to write {}", index_path.display()))?;

    Ok(())
}

fn add_job_import(contents: &mut String, module_name: &str, struct_name: &str) {
    let import = format!("use crate::jobs::{module_name}::{struct_name};");
    if contents.contains(&import) {
        return;
    }

    let mut insert_at = 0;
    let mut offset = 0;
    for line in contents.lines() {
        offset += line.len() + 1;
        if line.starts_with("use ") {
            insert_at = offset;
        }
    }

    contents.insert_str(insert_at, &format!("{import}\n"));
}

fn generate_job_test(root: &Path, module_name: &str, struct_name: &str) -> Result<()> {
    let test_path = root
        .join("tests/jobs")
        .join(format!("{module_name}_test.rs"));
    ensure_parent(&test_path)?;

    fs::write(
        &test_path,
        format!(
            r#"//! Integration tests for {struct_name}.

use peninsular::jobs::{{Job, Perform, JobError}};

use {crate_name}::jobs::{module_name}::{struct_name};

#[tokio::test]
async fn perform_runs_without_error() {{
    let job = {struct_name} {{}};

    job.perform().await.expect("perform should succeed");
}}

#[test]
fn job_metadata_is_correct() {{
    assert_eq!({struct_name}::NAME, "{struct_name}");
    assert_eq!({struct_name}::QUEUE, "default");
    assert_eq!({struct_name}::MAX_ATTEMPTS, 5);
}}
"#,
            crate_name = crate_name(root)?
        ),
    )
    .with_context(|| format!("failed to write {}", test_path.display()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_in_registry_adds_registration() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(
            root.path().join("src/jobs.rs"),
            "//! Jobs.\n\nuse peninsular::JobRegistry;\n\n\
             pub fn registry() -> JobRegistry {\n    \
             let mut registry = JobRegistry::new();\n    \
             register_all(&mut registry);\n    registry\n}\n\n\
             fn register_all(_registry: &mut JobRegistry) {}\n",
        )
        .unwrap();

        register_in_registry(root.path(), "send_email", "SendEmail").unwrap();
        register_in_registry(root.path(), "send_email", "SendEmail").unwrap();

        let contents = fs::read_to_string(root.path().join("src/jobs.rs")).unwrap();
        assert_eq!(
            contents
                .matches("use crate::jobs::send_email::SendEmail;")
                .count(),
            1
        );
        assert_eq!(
            contents
                .matches("registry.register::<SendEmail>();")
                .count(),
            1
        );
        assert!(contents.contains(
            "fn register_all(registry: &mut JobRegistry) {\n    \
             registry.register::<SendEmail>();\n}"
        ));
    }

    #[test]
    fn job_generates_source_module_registration_and_test() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\n",
        )
        .unwrap();
        fs::write(
            root.path().join("src/jobs.rs"),
            "use peninsular::JobRegistry;\n\nfn register_all(_registry: &mut JobRegistry) {}\n",
        )
        .unwrap();

        job(root.path(), "SendEmail").unwrap();

        let source = fs::read_to_string(root.path().join("src/jobs/send_email.rs")).unwrap();
        assert!(source.contains("pub struct SendEmail"));
        assert!(source.contains("impl Perform for SendEmail"));
        let index = fs::read_to_string(root.path().join("src/jobs.rs")).unwrap();
        assert!(index.contains("pub mod send_email;"));
        assert!(index.contains("use crate::jobs::send_email::SendEmail;"));
        assert!(index.contains("registry.register::<SendEmail>();"));
        let test = fs::read_to_string(root.path().join("tests/jobs/send_email_test.rs")).unwrap();
        assert!(test.contains("use my_app::jobs::send_email::SendEmail;"));
    }

    #[test]
    fn job_reports_missing_or_unbalanced_registry_function() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\n",
        )
        .unwrap();
        fs::write(root.path().join("src/jobs.rs"), "fn other() {}\n").unwrap();

        let missing = job(root.path(), "SendEmail").unwrap_err();
        assert!(missing.to_string().contains("missing the register_all"));

        fs::write(
            root.path().join("src/jobs.rs"),
            "fn register_all(_registry: &mut JobRegistry) {\n",
        )
        .unwrap();
        let unbalanced = job(root.path(), "OtherJob").unwrap_err();
        assert!(unbalanced.to_string().contains("unbalanced braces"));
    }
}
