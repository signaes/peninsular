//! Integration tests for the hello example.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use peninsular::TestApp;

use hello::controllers::posts::PostsController;

#[tokio::test]
async fn lists_seed_posts() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
        .resource::<PostsController>();
    let request = Request::builder()
        .uri("/posts")
        .body(Body::empty())
        .unwrap();
    let response = app.request(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();

    assert!(body.contains("Hello, world!"));
    assert!(body.contains("Second post"));
    assert!(body.contains("Second post"));
}

#[tokio::test]
async fn shows_a_single_post() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
        .resource::<PostsController>();
    let request = Request::builder()
        .uri("/posts/1")
        .body(Body::empty())
        .unwrap();
    let response = app.request(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();

    assert!(body.contains("Hello, world!"));
    assert!(body.contains("This is the first post."));
}

#[tokio::test]
async fn returns_not_found_for_missing_post() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap()
        .resource::<PostsController>();
    let request = Request::builder()
        .uri("/posts/999")
        .body(Body::empty())
        .unwrap();
    let response = app.request(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
