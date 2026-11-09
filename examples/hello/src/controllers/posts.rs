//! Posts controller.

use axum::response::{Html, IntoResponse, Response};
use peninsular::{Controller, ControllerContext, Error, Repository};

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
        let posts = repo.find_all(None).await?;
        let html = ctx.view().render_page(
            "index",
            serde_json::json!({
                "title": "All posts",
                "posts": posts.items,
            }),
        )?;

        Ok(Html(html).into_response())
    }

    async fn show(ctx: ControllerContext, id: i64) -> Result<Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let post = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;
        let html = ctx.view().render_page(
            "show",
            serde_json::json!({
                "title": post.title.clone(),
                "post": post,
            }),
        )?;

        Ok(Html(html).into_response())
    }
}
