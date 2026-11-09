//! Example Peninsular application.

use peninsular::{Application, Config};

use hello::controllers::posts::PostsController;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let config = Config::load().expect("failed to load configuration");
    let app = Application::new(config)
        .await
        .expect("failed to create application")
        .resource::<PostsController>();

    app.run().await.expect("server failed");
}
