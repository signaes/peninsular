//! Example Peninsular application.

use axum::routing::{get, post, put};
use peninsular::{Application, Config};

use hello::controllers::password_resets;
use hello::controllers::posts::PostsController;
use hello::views;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let config = Config::load()?;
    let view = views::view()?;
    let app = Application::new_with_view(config, view)
        .await?
        .resource::<PostsController>()
        .route("/password_resets/new", get(password_resets::new_handler))
        .route("/password_resets", post(password_resets::create_handler))
        .route("/password_resets/edit", get(password_resets::edit_handler))
        .route("/password_resets", put(password_resets::update_handler));

    app.run().await?;
    Ok(())
}
