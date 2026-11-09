//! Scaffold templates for `peninsular new`.

/// Return the contents of the generated `Peninsular.toml`.
pub fn peninsular_toml(name: &str) -> String {
    format!(
        r#"[application]
name = "{name}"
env = "development"

[server]
bind = "127.0.0.1:3000"

[database]
url = "sqlite:./db/development.db"
auto_migrate = true

[views]
root = "app/views"
default_layout = "application"

[sessions]
secret_key = "change-me-in-production"
cookie_name = "peninsular_session"
"#
    )
}

/// Return the contents of the generated `.gitignore`.
pub fn gitignore() -> &'static str {
    r#"/target
/db
/test.db
"#
}

/// Return the contents of the generated `src/main.rs`.
pub fn main_rs() -> &'static str {
    r#"//! Peninsular application entry point.

use peninsular::{Application, Config};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let config = Config::load().expect("failed to load configuration");
    let app = Application::new(config)
        .await
        .expect("failed to create application");

    app.run().await.expect("server failed");
}
"#
}

/// Return the contents of the generated `src/lib.rs`.
pub fn lib_rs() -> &'static str {
    r#"//! Peninsular application library.

pub mod controllers;
pub mod models;
"#
}

/// Return the contents of the generated `src/controllers.rs`.
pub fn controllers_rs() -> &'static str {
    "//! Application controllers.\n\n"
}

/// Return the contents of the generated `src/models.rs`.
pub fn models_rs() -> &'static str {
    "//! Application models.\n\n"
}

/// Return the contents of the generated `app/views/insular.json`.
pub fn insular_json() -> &'static str {
    r#"{
  "layout": "application"
}
"#
}

/// Return the contents of the generated default layout.
pub fn layout_html() -> &'static str {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{{ title }}</title>
</head>
<body>
  <main>
    <slot></slot>
  </main>
</body>
</html>
"#
}

/// Return the contents of the generated home page.
pub fn index_html() -> &'static str {
    r#"<h1>{{ title }}</h1>
<p>Welcome to your new Peninsular app.</p>
"#
}
