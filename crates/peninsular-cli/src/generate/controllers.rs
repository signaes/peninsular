//! Controller generator.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::generate::util::{
    crate_name, ensure_parent, pluralize, to_pascal_case, to_snake_case, update_module_index,
};

/// Generate a controller file and update the controllers module.
pub fn controller(root: &Path, name: &str) -> Result<()> {
    let singular_module = to_snake_case(name);
    let module_name = pluralize(&singular_module);
    let struct_name = to_pascal_case(name);
    let file_path = root
        .join("src/controllers")
        .join(format!("{module_name}.rs"));

    ensure_parent(&file_path)?;
    fs::write(
        &file_path,
        controller_source(&module_name, &singular_module, &struct_name),
    )
    .with_context(|| format!("failed to write {}", file_path.display()))?;

    update_module_index(root, "src/controllers", &module_name)?;
    generate_controller_test(root, &module_name, &struct_name)?;

    Ok(())
}

fn controller_source(module_name: &str, model_module: &str, struct_name: &str) -> String {
    format!(
        r#"//! {struct_name} controller.

use axum::response::{{Html, IntoResponse, Redirect, Response}};
use peninsular::{{Controller, ControllerContext, Error, Repository}};

use crate::models::{model_module}::{struct_name};

/// RESTful controller for {struct_name}.
#[derive(Clone)]
pub struct {struct_name}Controller;

impl Controller for {struct_name}Controller {{
    fn base_path() -> &'static str {{
        "/{module_name}"
    }}

    async fn index(ctx: ControllerContext) -> Result<Response, Error> {{
        let mut repo = ctx.repository::<{struct_name}>();
        let records = repo.find_all(None).await?;

        let html = ctx.view().render_page(
            "{module_name}/index",
            serde_json::json!({{
                "title": "All {struct_name}s",
                "records": records.items,
            }}),
        )?;

        Ok(Html(html).into_response())
    }}

    async fn new(ctx: ControllerContext) -> Result<Response, Error> {{
        let html = ctx.view().render_page(
            "{module_name}/new",
            serde_json::json!({{ "title": "New {struct_name}" }}),
        )?;
        Ok(Html(html).into_response())
    }}

    async fn show(ctx: ControllerContext, id: i64) -> Result<Response, Error> {{
        let mut repo = ctx.repository::<{struct_name}>();
        let record = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;

        let html = ctx.view().render_page(
            "{module_name}/show",
            serde_json::json!({{
                "title": record.title.clone(),
                "record": record,
            }}),
        )?;

        Ok(Html(html).into_response())
    }}

    async fn create(_ctx: ControllerContext) -> Result<Response, Error> {{
        // TODO: parse the form body, insert the record, then redirect.
        Ok(Redirect::to("/{module_name}").into_response())
    }}

    async fn edit(ctx: ControllerContext, id: i64) -> Result<Response, Error> {{
        let mut repo = ctx.repository::<{struct_name}>();
        let record = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;

        let html = ctx.view().render_page(
            "{module_name}/edit",
            serde_json::json!({{ "record": record }}),
        )?;

        Ok(Html(html).into_response())
    }}

    async fn update(_ctx: ControllerContext, _id: i64) -> Result<Response, Error> {{
        // TODO: parse the form body, update the record, then redirect.
        Ok(Redirect::to("/{module_name}").into_response())
    }}

    async fn destroy(_ctx: ControllerContext, _id: i64) -> Result<Response, Error> {{
        // TODO: delete the record, then redirect.
        Ok(Redirect::to("/{module_name}").into_response())
    }}
}}
"#
    )
}

fn generate_controller_test(root: &Path, module_name: &str, struct_name: &str) -> Result<()> {
    let test_path = root
        .join("tests/controllers")
        .join(format!("{module_name}_test.rs"));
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

    response.assert_ok();
}}
"#,
            crate_name = crate_name(root)?
        ),
    )
    .with_context(|| format!("failed to write {}", test_path.display()))?;

    Ok(())
}
