//! Example Peninsular application.

use peninsular::{Application, Config};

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
        .resource::<PostsController>();

    app.run().await.expect("server failed");
}
