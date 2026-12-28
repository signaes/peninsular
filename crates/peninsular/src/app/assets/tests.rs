use axum::extract::State;
use axum::http::Request;
use axum::response::IntoResponse;
use axum::routing::get;

use super::*;
use crate::config::Environment;
use crate::testing::TestApp;

const CSS: &str = "body{color:red}";
const FONT: &[u8] = &[0, 1, 2, 3];
const SVG: &str = "<svg></svg>";
const TOKENS: &str = ":root{--ink:#111}";

fn write_views(root: &Path) {
    let views = root.join("app/views");
    std::fs::create_dir_all(views.join("dist/static/fonts")).unwrap();
    std::fs::create_dir_all(views.join("pages")).unwrap();
    std::fs::create_dir_all(views.join("layouts")).unwrap();
    std::fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        views.join("layouts/application.html"),
        "<html><body><slot></slot></body></html>",
    )
    .unwrap();
    std::fs::write(views.join("pages/home.html"), "<h1>Home</h1>").unwrap();
    std::fs::write(views.join("dist/static/style.a0182bec.css"), CSS).unwrap();
    std::fs::write(views.join("dist/static/fonts/Inter.29160a80.ttf"), FONT).unwrap();
    std::fs::write(views.join("dist/static/logo.5c79.svg"), SVG).unwrap();
    std::fs::write(views.join("dist/insular-tokens.css"), TOKENS).unwrap();
    std::fs::write(
        views.join("dist/assets.json"),
        r#"{
            "/static/style.css": "/static/style.a0182bec.css",
            "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80.ttf",
            "/static/logo_sil.svg": "/static/logo.5c79.svg",
            "/insular-tokens.css": "/insular-tokens.css"
        }"#,
    )
    .unwrap();
}

async fn home(State(state): State<AppState>) -> Response {
    state
        .view
        .render_page("home", serde_json::json!({}))
        .unwrap()
        .into_response()
}

async fn custom_asset() -> &'static str {
    "custom"
}

#[tokio::test]
async fn serves_hashed_assets_logical_aliases_and_tokens() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let app = TestApp::new_in(dir.path()).await.unwrap();

    let hashed = app.get("/static/style.a0182bec.css").await.unwrap();
    hashed.assert_ok().assert_header("content-type", "text/css");
    assert_eq!(hashed.body().as_ref(), CSS.as_bytes());

    let alias = app.get("/static/style.css").await.unwrap();
    alias.assert_ok().assert_header("content-type", "text/css");
    assert_eq!(alias.body(), hashed.body());

    let font = app.get("/static/fonts/Inter.ttf").await.unwrap();
    font.assert_ok().assert_header("content-type", "font/ttf");
    assert_eq!(font.body().as_ref(), FONT);

    let svg = app.get("/static/logo_sil.svg").await.unwrap();
    svg.assert_ok()
        .assert_header("content-type", "image/svg+xml");
    assert_eq!(svg.body().as_ref(), SVG.as_bytes());

    let tokens = app.get("/insular-tokens.css").await.unwrap();
    tokens.assert_ok().assert_header("content-type", "text/css");
    assert_eq!(tokens.body().as_ref(), TOKENS.as_bytes());

    let head_request = Request::builder()
        .method(Method::HEAD)
        .uri("/static/style.css")
        .body(Body::empty())
        .unwrap();
    let head = app.request(head_request).await.unwrap();
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(
        head.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/css"
    );
    let head_body = axum::body::to_bytes(head.into_body(), usize::MAX)
        .await
        .unwrap();
    assert!(head_body.is_empty());

    let post = app
        .post("/static/style.css", serde_json::json!({}))
        .await
        .unwrap();
    post.assert_not_found();

    app.get("/static/missing.css")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/static/").await.unwrap().assert_not_found();
    app.get("/other").await.unwrap().assert_not_found();
}

const COMPILED_JS: &str = "const label = \"hello\";\nconsole.log(label);\n";

fn write_component_page(
    views: &Path,
    component: &str,
    sibling_file: &str,
    sibling_source: &str,
    built_file: &str,
    built_content: &str,
) {
    std::fs::create_dir_all(views.join("components")).unwrap();
    std::fs::create_dir_all(views.join("dist/components")).unwrap();
    std::fs::write(
        views.join("components").join(format!("{component}.html")),
        "<button>{{ label }}</button>",
    )
    .unwrap();
    std::fs::write(views.join("components").join(sibling_file), sibling_source).unwrap();
    std::fs::write(
        views.join("dist/components").join(built_file),
        built_content,
    )
    .unwrap();
    std::fs::write(
        views.join("pages/home.html"),
        format!(
            r#"<link rel="insular-import" href="../components/{component}.html"><{component} label="Go"></{component}>"#
        ),
    )
    .unwrap();
    std::fs::write(
        views.join("dist/assets.json"),
        format!(r#"{{"/components/{component}.js": "/components/{built_file}"}}"#),
    )
    .unwrap();
}

#[tokio::test]
async fn serves_component_assets_hashed_logical_with_types_and_rejects_traversal() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    std::fs::create_dir_all(views.join("dist/components/nested")).unwrap();
    std::fs::write(
        views.join("dist/components/counter.a1b2c3d4.js"),
        COMPILED_JS,
    )
    .unwrap();
    std::fs::write(views.join("dist/components/counter.55667788.css"), CSS).unwrap();
    std::fs::write(
        views.join("dist/assets.json"),
        r#"{
            "/components/counter.js": "/components/counter.a1b2c3d4.js",
            "/components/counter.css": "/components/counter.55667788.css",
            "/components/escape.js": "/components/../assets.json",
            "/components/outside.js": "/static/style.css"
        }"#,
    )
    .unwrap();
    let app = TestApp::new_in(dir.path()).await.unwrap();

    let hashed_js = app.get("/components/counter.a1b2c3d4.js").await.unwrap();
    hashed_js
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert_eq!(hashed_js.body().as_ref(), COMPILED_JS.as_bytes());

    let logical_js = app.get("/components/counter.js").await.unwrap();
    logical_js
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert_eq!(logical_js.body(), hashed_js.body());

    let hashed_css = app.get("/components/counter.55667788.css").await.unwrap();
    hashed_css
        .assert_ok()
        .assert_header("content-type", "text/css");
    assert_eq!(hashed_css.body().as_ref(), CSS.as_bytes());

    let logical_css = app.get("/components/counter.css").await.unwrap();
    logical_css
        .assert_ok()
        .assert_header("content-type", "text/css");
    assert_eq!(logical_css.body(), hashed_css.body());

    let head_request = Request::builder()
        .method(Method::HEAD)
        .uri("/components/counter.js")
        .body(Body::empty())
        .unwrap();
    let head = app.request(head_request).await.unwrap();
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(
        head.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/javascript"
    );
    let head_body = axum::body::to_bytes(head.into_body(), usize::MAX)
        .await
        .unwrap();
    assert!(head_body.is_empty());

    let post = app
        .post("/components/counter.js", serde_json::json!({}))
        .await
        .unwrap();
    post.assert_not_found();

    app.get("/components/missing.js")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/components/").await.unwrap().assert_not_found();
    app.get("/components/../assets.json")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/components/escape.js")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/components/outside.js")
        .await
        .unwrap()
        .assert_not_found();
}

#[tokio::test]
async fn runtime_page_links_typescript_component_script_and_serves_compiled_js() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    write_component_page(
        &views,
        "counter",
        "counter.ts",
        "const label: string = \"hello\"; console.log(label);",
        "counter.a1b2c3d4.js",
        COMPILED_JS,
    );
    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/", get(home));

    let page = app.get("/").await.unwrap();
    page.assert_ok();
    let html = page.text();
    let tag = r#"<script type="module" src="/components/counter.a1b2c3d4.js"></script>"#;
    let tag_at = html.find(tag).expect("component script tag");
    let body_end = html.find("</body>").unwrap();
    assert!(tag_at < body_end, "{html}");

    let script = app.get("/components/counter.a1b2c3d4.js").await.unwrap();
    script
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert_eq!(script.body().as_ref(), COMPILED_JS.as_bytes());

    let logical = app.get("/components/counter.js").await.unwrap();
    logical
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert_eq!(logical.body(), script.body());
}

#[tokio::test]
async fn runtime_page_links_javascript_only_component_script_and_serves_it() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    let js = "console.log('plain js');\n";
    write_component_page(
        &views,
        "counter",
        "counter.js",
        js,
        "counter.55667788.js",
        js,
    );
    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/", get(home));

    let page = app.get("/").await.unwrap();
    page.assert_ok();
    let html = page.text();
    let tag = r#"<script type="module" src="/components/counter.55667788.js"></script>"#;
    let tag_at = html.find(tag).expect("component script tag");
    let body_end = html.find("</body>").unwrap();
    assert!(tag_at < body_end, "{html}");

    let script = app.get("/components/counter.55667788.js").await.unwrap();
    script
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert_eq!(script.body().as_ref(), js.as_bytes());
}

#[tokio::test]
async fn missing_dist_is_404_per_request_and_app_still_serves_pages() {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join("app/views");
    std::fs::create_dir_all(views.join("pages")).unwrap();
    std::fs::create_dir_all(views.join("layouts")).unwrap();
    std::fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        views.join("layouts/application.html"),
        "<html><body><slot></slot></body></html>",
    )
    .unwrap();
    std::fs::write(views.join("pages/home.html"), "<h1>Home</h1>").unwrap();

    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/", get(home));

    app.get("/static/style.css")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/insular-tokens.css")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("Home");
}

#[tokio::test]
async fn application_routes_take_precedence_over_the_asset_mount() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/static/style.a0182bec.css", get(custom_asset))
        .route("/insular-tokens.css", get(custom_asset));

    app.get("/static/style.a0182bec.css")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("custom");
    app.get("/insular-tokens.css")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("custom");
    app.get("/static/style.css")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("content-type", "text/css");
}

#[tokio::test]
async fn manifest_paths_escaping_dist_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    std::fs::write(
        views.join("dist/assets.json"),
        r#"{
            "/static/secret.css": "/static/../assets.json",
            "/static/escape.css": "/etc/passwd"
        }"#,
    )
    .unwrap();
    let app = TestApp::new_in(dir.path()).await.unwrap();

    app.get("/static/secret.css")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/static/escape.css")
        .await
        .unwrap()
        .assert_not_found();
}

const STYLED_LAYOUT: &str = r#"<html><head><link rel="stylesheet" href="{{ static('style.css') }}"></head><body><slot></slot></body></html>"#;

const REBUILT_CSS: &str = "body{color:blue}";
const REBUILT_MANIFEST: &str = r#"{
    "/static/style.css": "/static/style.b1c2d3e4f5.css",
    "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80.ttf",
    "/static/logo_sil.svg": "/static/logo.5c79.svg",
    "/insular-tokens.css": "/insular-tokens.css"
}"#;

fn rewrite_rebuilt_assets(views: &Path) {
    std::fs::write(views.join("dist/static/style.b1c2d3e4f5.css"), REBUILT_CSS).unwrap();
    std::fs::write(views.join("dist/assets.json"), REBUILT_MANIFEST).unwrap();
}

async fn dev_styled_app(dir: &tempfile::TempDir, env: Environment) -> TestApp {
    let views = dir.path().join("app/views");
    std::fs::write(views.join("layouts/application.html"), STYLED_LAYOUT).unwrap();
    TestApp::new_in_with_env(dir.path(), env)
        .await
        .unwrap()
        .route("/", get(home))
}

#[tokio::test]
async fn development_refreshes_rewritten_manifest_for_pages_and_asset_fallback() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    let app = dev_styled_app(&dir, Environment::Development).await;

    app.get("/")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("/static/style.a0182bec.css");

    rewrite_rebuilt_assets(&views);

    app.get("/")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("/static/style.b1c2d3e4f5.css")
        .assert_does_not_contain("/static/style.a0182bec.css");

    let logical = app.get("/static/style.css").await.unwrap();
    logical
        .assert_ok()
        .assert_header("content-type", "text/css");
    assert_eq!(logical.body().as_ref(), REBUILT_CSS.as_bytes());

    let hashed = app.get("/static/style.b1c2d3e4f5.css").await.unwrap();
    hashed.assert_ok();
    assert_eq!(hashed.body().as_ref(), REBUILT_CSS.as_bytes());
}

#[tokio::test]
async fn production_keeps_startup_manifest_after_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    let app = dev_styled_app(&dir, Environment::Production).await;

    rewrite_rebuilt_assets(&views);

    app.get("/")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("/static/style.a0182bec.css")
        .assert_does_not_contain("/static/style.b1c2d3e4f5.css");

    let logical = app.get("/static/style.css").await.unwrap();
    logical.assert_ok();
    assert_eq!(logical.body().as_ref(), CSS.as_bytes());
}

#[tokio::test]
async fn development_broken_manifest_keeps_last_good_pages_and_assets() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    let app = dev_styled_app(&dir, Environment::Development).await;

    std::fs::write(views.join("dist/assets.json"), "{not json").unwrap();

    app.get("/")
        .await
        .unwrap()
        .assert_ok()
        .assert_contains("/static/style.a0182bec.css");

    let logical = app.get("/static/style.css").await.unwrap();
    logical
        .assert_ok()
        .assert_header("content-type", "text/css");
    assert_eq!(logical.body().as_ref(), CSS.as_bytes());
}

#[test]
fn content_type_table_covers_built_asset_extensions() {
    let cases = [
        ("style.css", "text/css"),
        ("app.js", "text/javascript"),
        ("app.mjs", "text/javascript"),
        ("data.json", "application/json"),
        ("app.js.map", "application/json"),
        ("Inter.ttf", "font/ttf"),
        ("Inter.otf", "font/otf"),
        ("Inter.woff", "font/woff"),
        ("Inter.woff2", "font/woff2"),
        ("logo.svg", "image/svg+xml"),
        ("logo.png", "image/png"),
        ("photo.jpg", "image/jpeg"),
        ("photo.jpeg", "image/jpeg"),
        ("anim.gif", "image/gif"),
        ("photo.webp", "image/webp"),
        ("favicon.ico", "image/x-icon"),
        ("app.wasm", "application/wasm"),
        ("page.html", "text/html; charset=utf-8"),
        ("robots.txt", "text/plain; charset=utf-8"),
        ("STYLE.CSS", "text/css"),
        ("README", "application/octet-stream"),
        ("archive.unknown", "application/octet-stream"),
    ];

    for (name, expected) in cases {
        assert_eq!(content_type_for(Path::new(name)), expected, "{name}");
    }
}

#[test]
fn dist_file_path_rejects_traversal_and_empty_paths() {
    let root = Path::new("/tmp/views");

    assert_eq!(
        dist_file_path(root, "static/style.css"),
        Some(root.join("dist/static/style.css"))
    );
    assert_eq!(dist_file_path(root, ""), None);
    assert_eq!(dist_file_path(root, "../secret"), None);
    assert_eq!(dist_file_path(root, "static/../secret"), None);
    assert_eq!(dist_file_path(root, "/etc/passwd"), None);
}

const SALT_PAGE: &str =
    r#"<button @click="toggle('.menu', 'open')">Toggle</button><div class="menu"></div>"#;

async fn salt_home(State(state): State<AppState>) -> Response {
    state
        .view
        .render_page("salt", serde_json::json!({}))
        .unwrap()
        .into_response()
}

fn salt_script_src(html: &str) -> String {
    let marker = r#"<script type="module" src=""#;
    let start = html.find(marker).expect("salt script tag") + marker.len();
    let end = html[start..].find('"').expect("salt script src end");

    html[start..start + end].to_string()
}

#[tokio::test]
async fn salt_bundle_is_served_from_dist_and_unknown_names_404() {
    let dir = tempfile::tempdir().unwrap();
    write_views(dir.path());
    let views = dir.path().join("app/views");
    std::fs::write(views.join("pages/salt.html"), SALT_PAGE).unwrap();
    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/", get(salt_home));

    let page = app.get("/").await.unwrap();
    page.assert_ok();
    let src = salt_script_src(&page.text());
    assert!(src.starts_with("/salt-"), "{src}");

    let bundle = app.get(&src).await.unwrap();
    bundle
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert!(bundle.text().contains("classList.toggle"));
    assert!(bundle.text().contains("\"toggle\": toggle"));

    app.get("/salt-deadbeefdeadbeef.js")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/salt-nope.js").await.unwrap().assert_not_found();
    app.get("/salt-0000000000000000.js")
        .await
        .unwrap()
        .assert_not_found();
}

#[tokio::test]
async fn missing_dist_with_salt_page_writes_and_serves_the_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join("app/views");
    std::fs::create_dir_all(views.join("pages")).unwrap();
    std::fs::create_dir_all(views.join("layouts")).unwrap();
    std::fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        views.join("layouts/application.html"),
        "<html><body><slot></slot></body></html>",
    )
    .unwrap();
    std::fs::write(views.join("pages/salt.html"), SALT_PAGE).unwrap();
    let app = TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/", get(salt_home));

    let page = app.get("/").await.unwrap();
    page.assert_ok();
    let src = salt_script_src(&page.text());

    let bundle = app.get(&src).await.unwrap();
    bundle
        .assert_ok()
        .assert_header("content-type", "text/javascript");
    assert!(bundle.text().contains("classList.toggle"));

    app.get("/salt-ffffffffffffffff.js")
        .await
        .unwrap()
        .assert_not_found();
}
