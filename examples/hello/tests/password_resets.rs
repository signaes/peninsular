//! Integration tests for password reset flow.

use axum::routing::{get, post, put};
use peninsular::auth::request_reset;
use peninsular::{Repository, SqlxResetTokenStore, TestApp};

use hello::controllers::password_resets;
use hello::controllers::posts::PostsController;
use hello::models::user::{User, verify_password};

async fn build_app() -> TestApp {
    TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
        .resource::<PostsController>()
        .route("/password_resets/new", get(password_resets::new_handler))
        .route("/password_resets", post(password_resets::create_handler))
        .route("/password_resets/edit", get(password_resets::edit_handler))
        .route("/password_resets", put(password_resets::update_handler))
}

#[tokio::test]
async fn shows_reset_request_form() {
    let app = build_app().await;

    let response = app.get("/password_resets/new").await.unwrap();

    response.assert_ok();
    response.assert_contains("Reset password");
    response.assert_contains(r#"<input type="hidden" name="csrf_token" value=""#);
    response.assert_does_not_contain(r#"name="csrf_token" value="""#);
}

#[tokio::test]
async fn requests_reset_for_existing_email() {
    let app = build_app().await;
    let (csrf_token, cookie) = app.csrf_token();

    let response = app
        .with_cookie(cookie)
        .post_form(
            "/password_resets",
            &[
                ("csrf_token", csrf_token),
                ("email", "ada@example.com".to_string()),
            ],
        )
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?sent=true");
}

#[tokio::test]
async fn requests_reset_for_unknown_email_does_not_leak() {
    let app = build_app().await;
    let (csrf_token, cookie) = app.csrf_token();

    let response = app
        .with_cookie(cookie)
        .post_form(
            "/password_resets",
            &[
                ("csrf_token", csrf_token),
                ("email", "nobody@example.com".to_string()),
            ],
        )
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?sent=true");
}

#[tokio::test]
async fn resets_password_with_valid_token() {
    let app = build_app().await;
    let (csrf_token, cookie) = app.csrf_token();
    let app = app.with_cookie(cookie);

    let token = request_reset::<User, _>(app.db(), &SqlxResetTokenStore, "ada@example.com")
        .await
        .unwrap()
        .expect("user exists");

    let response = app
        .put_form(
            "/password_resets",
            &[
                ("csrf_token", csrf_token),
                ("token", token.as_str().to_string()),
                ("password", "new-password".to_string()),
                ("password_confirmation", "new-password".to_string()),
            ],
        )
        .await
        .unwrap();

    response.assert_redirect("/password_resets/new?reset=true");

    let mut repo = app.repository::<User>();
    let user = repo.find_by_id(1).await.unwrap().unwrap();
    assert!(verify_password("new-password", &user.password_hash).unwrap());
}

#[tokio::test]
async fn rejects_invalid_csrf_token() {
    let app = build_app().await;
    let (_csrf_token, cookie) = app.csrf_token();

    let response = app
        .with_cookie(cookie)
        .post_form(
            "/password_resets",
            &[
                ("csrf_token", "wrong-token".to_string()),
                ("email", "ada@example.com".to_string()),
            ],
        )
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 403);
}

#[tokio::test]
async fn invalidates_existing_sessions_after_reset() {
    let app = build_app().await;
    let (csrf_token, cookie) = app.csrf_token();
    let app = app.with_cookie(cookie);

    let token = request_reset::<User, _>(app.db(), &SqlxResetTokenStore, "ada@example.com")
        .await
        .unwrap()
        .expect("user exists");

    app.put_form(
        "/password_resets",
        &[
            ("csrf_token", csrf_token),
            ("token", token.as_str().to_string()),
            ("password", "new-password".to_string()),
            ("password_confirmation", "new-password".to_string()),
        ],
    )
    .await
    .unwrap();

    let mut repo = app.repository::<User>();
    let user = repo.find_by_id(1).await.unwrap().unwrap();
    assert_eq!(user.auth_version, 2);
}
