//! Integration tests for password reset flow.

use axum::routing::{get, post, put};
use peninsular::auth::request_reset;
use peninsular::{Repository, SqlxResetTokenStore, TestApp};

use hello::controllers::password_resets;
use hello::controllers::posts::PostsController;
use hello::models::user::{User, verify_password};

#[tokio::test]
async fn shows_reset_request_form() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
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

    let response = app.get("/password_resets/new").await.unwrap();

    response.assert_ok();
    response.assert_contains("Reset password");
}

#[tokio::test]
async fn requests_reset_for_existing_email() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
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

    let response = app
        .post_form("/password_resets", &[("email", "ada@example.com")])
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?sent=true");
}

#[tokio::test]
async fn requests_reset_for_unknown_email_does_not_leak() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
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

    let response = app
        .post_form("/password_resets", &[("email", "nobody@example.com")])
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?sent=true");
}

#[tokio::test]
async fn resets_password_with_valid_token() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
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

    let token = request_reset::<User, _>(app.db(), &SqlxResetTokenStore, "ada@example.com")
        .await
        .unwrap()
        .expect("user exists");

    let response = app
        .put_form(
            &format!("/password_resets/{}", token.as_str()),
            &[
                ("password", "new-password"),
                ("password_confirmation", "new-password"),
            ],
        )
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?reset=true");

    let mut repo = app.repository::<User>();
    let user = repo.find_by_id(1).await.unwrap().unwrap();
    assert!(verify_password("new-password", &user.password_hash).unwrap());
}
