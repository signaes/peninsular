//! Integration test for `embed_views!` with a binary asset under the views root.

peninsular::embed_views!("tests/fixtures/embed_views/views");

#[tokio::test]
async fn renders_text_views_and_skips_binary_assets() {
    #[cfg(not(debug_assertions))]
    let _ = std::fs::remove_dir_all(embedded_temp_root());

    let view = view().unwrap();
    let page = view
        .render_page("index", serde_json::json!({"title": "Embedded"}))
        .unwrap();
    let response = axum::response::IntoResponse::into_response(page);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();

    assert!(body.contains("Embedded"));

    #[cfg(not(debug_assertions))]
    {
        let root = embedded_temp_root();
        assert!(root.join("pages/index.html").exists());
        assert!(!root.join("static/fonts/Inter.ttf").exists());
    }
}

#[cfg(not(debug_assertions))]
fn embedded_temp_root() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("peninsular_views_{}", env!("CARGO_PKG_NAME")))
}
