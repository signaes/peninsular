//! Posts controller.

use axum::response::{Html, IntoResponse, Response};
use peninsular::{AppState, Controller, Error, Model};

use crate::models::post::Post;

/// RESTful controller for blog posts.
#[derive(Clone)]
pub struct PostsController;

impl Controller for PostsController {
    fn base_path() -> &'static str {
        "/posts"
    }

    async fn index(state: AppState) -> Result<Response, Error> {
        let posts = Post::find_all(&state.db).await?;
        let html = state.view.render_page(
            "index",
            serde_json::json!({
                "title": "All posts",
                "posts": posts,
            }),
        )?;

        Ok(Html(html).into_response())
    }

    async fn show(state: AppState, id: i64) -> Result<Response, Error> {
        let post = Post::find_by_id(&state.db, id)
            .await?
            .ok_or(Error::NotFound)?;
        let html = state.view.render_page(
            "show",
            serde_json::json!({
                "title": post.title.clone(),
                "post": post,
            }),
        )?;

        Ok(Html(html).into_response())
    }
}
