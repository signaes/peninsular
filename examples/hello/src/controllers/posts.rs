//! Posts controller.

use axum::response::{IntoResponse, Response};
use peninsular::{Controller, ControllerContext, Error, Query, Repository};

use crate::models::post::Post;

/// RESTful controller for blog posts.
#[derive(Clone)]
pub struct PostsController;

impl Controller for PostsController {
    fn base_path() -> &'static str {
        "/posts"
    }

    async fn index(ctx: ControllerContext) -> Result<Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let posts = repo.find_all(Query::all()).await?;
        let page = ctx.view().render_page(
            "index",
            serde_json::json!({
                "title": "All posts",
                "posts": posts.items,
            }),
        )?;

        Ok(page.into_response())
    }

    async fn show(ctx: ControllerContext, id: i64) -> Result<Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let post = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;
        let page = ctx.view().render_page(
            "show",
            serde_json::json!({
                "title": post.title.clone(),
                "post": post,
            }),
        )?;

        Ok(page.into_response())
    }
}
