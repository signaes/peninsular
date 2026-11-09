//! Example Peninsular application.

use axum::routing::{get, post, put};
use peninsular::{Application, Config};

use hello::controllers::password_resets;
use hello::controllers::posts::PostsController;
use hello::views;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let config = Config::load().expect("failed to load configuration");
    let view = views::view().expect("failed to load views");
    let app = Application::new_with_view(config, view)
        .await
        .expect("failed to create application")
        .resource::<PostsController>()
        .route("/password_resets/new", get(password_resets::new_handler))
        .route("/password_resets", post(password_resets::create_handler))
        .route(
            "/password_resets/{token}/edit",
            get(password_resets::edit_handler),
        )
        .route(
            "/password_resets/{token}",
            put(password_resets::update_handler),
        );

    app.run().await.expect("server failed");
}
