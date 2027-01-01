use super::*;

const CSRF_FORM: &str = r#"<form method="post" action="/form"><input type="hidden" name="csrf_token" value="{{ csrf_token() }}" :if="csrf_token()"><input type="text" name="title"></form>"#;

const LAYOUT: &str = r#"<!DOCTYPE html>
<html>
<head>
  <title>{{ title }}</title>
</head>
<body>
  <link rel="stylesheet" href="{{ static('style.css') }}">
  <style>
    @font-face {
      font-family: 'Inter';
      src: url({{ static('fonts/Inter.ttf') }}) format('truetype');
    }
  </style>
  <main><slot></slot></main>
</body>
</html>"#;

fn views_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("views");
    std::fs::create_dir_all(root.join("layouts")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("components")).unwrap();
    std::fs::write(root.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(root.join("layouts/application.html"), LAYOUT).unwrap();
    std::fs::write(root.join("pages/hello.html"), "<h1>{{ title }}</h1>").unwrap();
    std::fs::write(
        root.join("components/badge.html"),
        r#"<span class="badge"><img src="{{ static('logo.svg') }}">{{ label }}</span>"#,
    )
    .unwrap();
    dir
}

fn write_manifest(root: &std::path::Path, body: &str) {
    let dist = root.join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("assets.json"), body).unwrap();
}

fn render_page_html(view: &View, name: &str, props: serde_json::Value) -> String {
    let page = view.render_page(name, props).unwrap();
    insular::render_nodes(&page.nodes)
}

#[test]
fn runtime_page_resolves_hashed_assets_and_tokens_link() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{
            "/static/style.css": "/static/style.a0182bec372289b2.css",
            "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80ff49ddca.ttf",
            "/static/logo.svg": "/static/logo.5c797ec8027ac4df.svg",
            "/insular-tokens.css": "/insular-tokens.css"
        }"#,
    );

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(html.contains(r#"href="/static/style.a0182bec372289b2.css""#));
    assert!(html.contains("url(/static/fonts/Inter.29160a80ff49ddca.ttf)"));
    assert!(html.contains(r#"<head><link rel="stylesheet" href="/insular-tokens.css">"#));
    let tokens_at = html.find("/insular-tokens.css").unwrap();
    let head_end = html.find("</head>").unwrap();
    assert!(tokens_at < head_end);
    assert_eq!(html.matches("/insular-tokens.css").count(), 1);
    assert!(!html.contains(r#"href="""#));
    assert!(!html.contains("url()"));

    let fragment = view
        .render_component("badge", serde_json::json!({"label": "New"}))
        .unwrap();
    let fragment_html = insular::render_nodes(&fragment.nodes);
    assert!(fragment_html.contains(r#"src="/static/logo.5c797ec8027ac4df.svg""#));
    assert!(!fragment_html.contains("/insular-tokens.css"));
}

#[test]
fn runtime_page_is_deterministic_across_renders_and_loads() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{
            "/static/style.css": "/static/style.a0182bec372289b2.css",
            "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80ff49ddca.ttf",
            "/insular-tokens.css": "/insular-tokens.css"
        }"#,
    );

    let first = View::load(&root).unwrap();
    let second = View::load(&root).unwrap();
    let props = serde_json::json!({"title": "Hello"});

    let html_a = render_page_html(&first, "hello", props.clone());
    let html_b = render_page_html(&first, "hello", props.clone());
    let html_c = render_page_html(&second, "hello", props);

    assert_eq!(html_a, html_b);
    assert_eq!(html_a, html_c);
}

#[test]
fn runtime_page_falls_back_to_logical_paths_without_manifest() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    let view = View::load(&root).unwrap();

    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(html.contains(r#"href="/static/style.css""#));
    assert!(html.contains("url(/static/fonts/Inter.ttf)"));
    assert!(!html.contains(r#"href="""#));
    assert!(!html.contains("url()"));
    assert!(!html.contains("/insular-tokens.css"));
}

#[test]
fn runtime_page_keeps_logical_path_for_entry_absent_from_manifest() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{"/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80ff49ddca.ttf"}"#,
    );

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(html.contains(r#"href="/static/style.css""#));
    assert!(html.contains("url(/static/fonts/Inter.29160a80ff49ddca.ttf)"));
    assert!(!html.contains("/insular-tokens.css"));
}

#[test]
fn runtime_page_links_tokens_file_built_next_to_manifest() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(&root, r#"{}"#);
    std::fs::write(root.join("dist/insular-tokens.css"), ":root {}").unwrap();

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(html.contains(r#"<link rel="stylesheet" href="/insular-tokens.css">"#));
}

#[test]
fn development_view_refreshes_manifest_when_assets_json_changes() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{
            "/static/style.css": "/static/style.aaaa1111.css",
            "/static/logo.svg": "/static/logo.old.svg",
            "/insular-tokens.css": "/insular-tokens.old.css"
        }"#,
    );

    let view = View::load(&root)
        .unwrap()
        .with_environment(crate::config::Environment::Development);
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));
    assert!(html.contains("/static/style.aaaa1111.css"));
    assert!(html.contains("/insular-tokens.old.css"));

    write_manifest(
        &root,
        r#"{
            "/static/style.css": "/static/style.bbbb2222.css",
            "/static/logo.svg": "/static/logo.new.svg",
            "/insular-tokens.css": "/insular-tokens.new.css"
        }"#,
    );

    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));
    assert!(html.contains("/static/style.bbbb2222.css"));
    assert!(html.contains("/insular-tokens.new.css"));
    assert!(!html.contains("aaaa1111"));
    assert!(!html.contains("insular-tokens.old.css"));

    let fragment = view
        .render_component("badge", serde_json::json!({"label": "New"}))
        .unwrap();
    let fragment_html = insular::render_nodes(&fragment.nodes);
    assert!(fragment_html.contains("/static/logo.new.svg"));
}

#[test]
fn production_view_keeps_manifest_loaded_at_startup() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{"/static/style.css": "/static/style.aaaa1111.css"}"#,
    );

    let view = View::load(&root)
        .unwrap()
        .with_environment(crate::config::Environment::Production);
    write_manifest(
        &root,
        r#"{"/static/style.css": "/static/style.bbbb2222.css"}"#,
    );

    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));
    assert!(html.contains("/static/style.aaaa1111.css"));
    assert!(!html.contains("bbbb2222"));
}

#[test]
fn development_view_keeps_last_good_manifest_on_broken_or_missing_manifest() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_manifest(
        &root,
        r#"{"/static/style.css": "/static/style.aaaa1111.css"}"#,
    );

    let view = View::load(&root)
        .unwrap()
        .with_environment(crate::config::Environment::Development);

    write_manifest(&root, "{not json");
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));
    assert!(html.contains("/static/style.aaaa1111.css"));

    std::fs::remove_file(root.join("dist/assets.json")).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));
    assert!(html.contains("/static/style.aaaa1111.css"));
}

#[test]
fn runtime_page_merges_data_collections_sidecar_and_page_metadata() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::create_dir_all(root.join("collections/posts")).unwrap();
    std::fs::write(root.join("data/site_name.json"), r#""Peninsular""#).unwrap();
    std::fs::write(
        root.join("collections/posts/one.json"),
        r#"{"title":"One"}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hello.json"),
        r#"{"subtitle":"From sidecar","layout":"application"}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hello.html"),
        "<h1>{{ title }}</h1><p>{{ subtitle }}</p><span>{{ site_name }}</span><em>{{ page.url }}</em><b>{{ page.path }}</b><i>{{ collections.posts[0].title }}</i>",
    )
    .unwrap();

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(html.contains("From sidecar"));
    assert!(html.contains("Peninsular"));
    assert!(html.contains("<em>/hello/</em>"));
    assert!(html.contains("<b>pages/hello.html</b>"));
    assert!(html.contains("<i>One</i>"));
}

#[test]
fn runtime_render_reports_page_prop_and_layout_errors() {
    let dir = views_fixture();
    let root = dir.path().join("views");

    std::fs::write(
        root.join("pages/reserved.html"),
        r#"<template slot="title">T</template><p>body</p>"#,
    )
    .unwrap();
    let view = View::load(&root).unwrap();
    let orphan = Fragment::from_template(&view, "reserved", serde_json::json!({})).unwrap_err();
    assert!(orphan.to_string().contains("no layout is selected"));

    let reserved = view
        .render_page("hello", serde_json::json!({"title": "Hi", "page": {}}))
        .unwrap_err();
    assert!(reserved.to_string().contains("reserved prop name"));

    std::fs::write(
        root.join("pages/full.html"),
        "<!DOCTYPE html><html><head></head><body>full</body></html>",
    )
    .unwrap();
    let full = view.render_page("full", serde_json::json!({})).unwrap_err();
    assert!(
        full.to_string()
            .contains("full-document pages cannot use a layout")
    );

    std::fs::write(root.join("insular.json"), r#"{"layout": "missing"}"#).unwrap();
    let missing_layout = View::load(&root).unwrap();
    let err = missing_layout
        .render_page("hello", serde_json::json!({"title": "Hi"}))
        .unwrap_err();
    assert!(err.to_string().contains("missing layout `missing`"));

    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/page.json"), r#"{}"#).unwrap();
    std::fs::write(root.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    let reserved_data = View::load(&root).unwrap();
    let err = reserved_data
        .render_page("hello", serde_json::json!({"title": "Hi"}))
        .unwrap_err();
    assert!(err.to_string().contains("reserved prop name"));
}

#[test]
fn runtime_page_fills_named_slots_with_manifest_assets() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(
        root.join("layouts/named.html"),
        r#"<html><head><title>{{ title }}</title></head><body><header><slot name="header"></slot></header><main><slot></slot></main></body></html>"#,
    )
    .unwrap();
    std::fs::write(
        root.join("pages/named.html"),
        r#"<template slot="header"><img src="{{ static('logo.svg') }}"></template><h1>{{ title }}</h1>"#,
    )
    .unwrap();
    std::fs::write(root.join("insular.json"), r#"{"layout": "named"}"#).unwrap();
    write_manifest(
        &root,
        r#"{"/static/logo.svg": "/static/logo.5c797ec8027ac4df.svg"}"#,
    );

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "named", serde_json::json!({"title": "Named"}));

    assert!(html.contains(r#"<header><img src="/static/logo.5c797ec8027ac4df.svg"></header>"#));
    assert!(html.contains("<main><h1>Named</h1></main>"));
}

#[test]
fn runtime_render_supports_explicit_layout_override() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    let view = View::load(&root).unwrap();
    let props = super::serialize_props(serde_json::json!({"title": "Override"})).unwrap();

    let nodes = super::render::render_page(
        &view,
        "hello",
        &props,
        Some(Some("application")),
        &RenderContext::default(),
    )
    .unwrap();
    let html = insular::render_nodes(&nodes);

    assert!(html.contains("<h1>Override</h1>"));
}

#[test]
fn runtime_render_reports_unreadable_page() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(root.join("pages/broken.html"), [0xff, 0xfe]).unwrap();
    let view = View::load(&root).unwrap();

    let err = view
        .render_page("broken", serde_json::json!({}))
        .unwrap_err();

    assert!(err.to_string().contains("cannot read page"));
}

#[test]
fn runtime_render_reports_sidecar_errors() {
    let dir = views_fixture();
    let root = dir.path().join("views");

    std::fs::write(root.join("pages/hello.json"), r#"["not", "object"]"#).unwrap();
    let view = View::load(&root).unwrap();
    let err = view
        .render_page("hello", serde_json::json!({"title": "Hi"}))
        .unwrap_err();
    assert!(err.to_string().contains("must be a JSON object"));

    std::fs::write(root.join("pages/hello.json"), r#"{"site": {}}"#).unwrap();
    let view = View::load(&root).unwrap();
    let err = view
        .render_page("hello", serde_json::json!({"title": "Hi"}))
        .unwrap_err();
    assert!(err.to_string().contains("reserved prop name"));

    std::fs::write(root.join("pages/hello.json"), r#"{bad json"#).unwrap();
    let view = View::load(&root).unwrap();
    let err = view
        .render_page("hello", serde_json::json!({"title": "Hi"}))
        .unwrap_err();
    assert!(err.to_string().contains("JSON error"));
}

#[test]
fn runtime_csrf_token_helper_renders_escaped_hidden_field() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(root.join("pages/form.html"), CSRF_FORM).unwrap();
    std::fs::write(
        root.join("components/csrf_form.html"),
        r#"<input type="hidden" name="csrf_token" value="{{ csrf_token() }}" :if="csrf_token()">"#,
    )
    .unwrap();

    let view = View::load(&root).unwrap();
    let request_view = RequestView::new(&view, Some("a\"b&c<d>".to_string()));
    let page = request_view
        .render_page("form", serde_json::json!({}))
        .unwrap();
    let html = insular::render_nodes(&page.nodes);

    assert!(
        html.contains(r#"<input type="hidden" name="csrf_token" value="a&quot;b&amp;c&lt;d&gt;">"#),
        "{html}"
    );

    let fragment = request_view
        .render_component("csrf_form", serde_json::json!({}))
        .unwrap();
    assert_eq!(
        insular::render_nodes(&fragment.nodes),
        r#"<input type="hidden" name="csrf_token" value="a&quot;b&amp;c&lt;d&gt;">"#
    );
}

#[test]
fn runtime_csrf_token_helper_is_skipped_when_token_is_absent() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(root.join("pages/form.html"), CSRF_FORM).unwrap();
    std::fs::write(
        root.join("components/csrf_form.html"),
        r#"<input type="hidden" name="csrf_token" value="{{ csrf_token() }}" :if="csrf_token()">"#,
    )
    .unwrap();

    let view = View::load(&root).unwrap();
    let page = view.render_page("form", serde_json::json!({})).unwrap();
    let html = insular::render_nodes(&page.nodes);
    assert!(!html.contains("csrf_token"), "{html}");
    assert!(!html.contains(r#"type="hidden""#), "{html}");

    let empty = RequestView::new(&view, Some(String::new()));
    let page = empty.render_page("form", serde_json::json!({})).unwrap();
    let html = insular::render_nodes(&page.nodes);
    assert!(!html.contains("csrf_token"), "{html}");

    let fragment = view
        .render_component("csrf_form", serde_json::json!({}))
        .unwrap();
    assert_eq!(insular::render_nodes(&fragment.nodes), "");
}

#[derive(serde::Deserialize)]
struct CsrfFormPayload {
    csrf_token: String,
    title: String,
}

impl crate::HasCsrfToken for CsrfFormPayload {
    fn csrf_token(&self) -> &str {
        &self.csrf_token
    }
}

async fn render_csrf_form(
    ::axum::extract::State(state): ::axum::extract::State<crate::AppState>,
    ::axum::extract::Extension(session): ::axum::extract::Extension<crate::Session>,
) -> Result<::axum::response::Response, crate::Error> {
    let ctx = crate::ControllerContext::new(state, session);
    let page = ctx.view().render_page("form", serde_json::json!({}))?;
    Ok(::axum::response::IntoResponse::into_response(page))
}

async fn submit_csrf_form(
    crate::CsrfForm(form): crate::CsrfForm<CsrfFormPayload>,
) -> ::axum::response::Response {
    ::axum::response::IntoResponse::into_response(format!("saved {}", form.title))
}

#[tokio::test]
async fn rendered_csrf_field_posts_and_passes_csrf_form() {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join("app/views");
    std::fs::create_dir_all(views.join("pages")).unwrap();
    std::fs::create_dir_all(views.join("layouts")).unwrap();
    std::fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        views.join("layouts/application.html"),
        "<main><slot></slot></main>",
    )
    .unwrap();
    std::fs::write(views.join("pages/form.html"), CSRF_FORM).unwrap();

    let app = crate::testing::TestApp::new_in(dir.path())
        .await
        .unwrap()
        .route("/form", ::axum::routing::get(render_csrf_form))
        .route("/form", ::axum::routing::post(submit_csrf_form));

    let (token, cookie) = app.csrf_token();
    let app = app.with_cookie(cookie);
    let page = app.get("/form").await.unwrap();
    page.assert_ok();
    let expected = format!(r#"<input type="hidden" name="csrf_token" value="{token}">"#);
    page.assert_contains(&expected);

    let submitted = app
        .post_form(
            "/form",
            &[("csrf_token", token), ("title", "Hello".to_string())],
        )
        .await
        .unwrap();
    submitted.assert_ok().assert_contains("saved Hello");
}

const SALT_PAGE: &str =
    r#"<button @click="toggle('.menu', 'open')">Toggle</button><div class="menu"></div>"#;

fn salt_script_src(html: &str) -> Option<String> {
    let marker = r#"<script type="module" src=""#;
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find('"')?;

    Some(html[start..start + end].to_string())
}

fn write_salt_page(root: &std::path::Path, name: &str, template: &str) {
    std::fs::write(root.join("pages").join(format!("{name}.html")), template).unwrap();
}

#[test]
fn runtime_page_injects_salt_script_and_writes_bundle_for_actual_usage() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(&root, "salt", SALT_PAGE);
    let view = View::load(&root).unwrap();

    let html = render_page_html(&view, "salt", serde_json::json!({}));
    let src = salt_script_src(&html).expect("salt script tag");
    assert!(src.starts_with("/salt-"), "{src}");
    assert!(src.ends_with(".js"), "{src}");

    let tag = format!(r#"<script type="module" src="{src}"></script>"#);
    let tag_at = html.find(&tag).expect("salt script tag in html");
    let body_end = html.find("</body>").unwrap();
    assert!(tag_at < body_end, "{html}");

    let name = src.trim_start_matches('/');
    let bundle = std::fs::read_to_string(root.join("dist").join(name)).unwrap();
    assert!(bundle.contains("function toggle"), "{bundle}");
    assert!(bundle.contains("classList.toggle"), "{bundle}");
    assert!(bundle.contains("\"toggle\": toggle"), "{bundle}");
}

#[test]
fn runtime_page_without_salt_writes_no_bundle_and_injects_no_script() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    let view = View::load(&root).unwrap();

    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(!html.contains("salt-"), "{html}");
    assert!(!root.join("dist").exists());
}

#[test]
fn runtime_salt_usage_follows_the_rendered_nodes() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(
        &root,
        "conditional",
        r#"<button @click="toggle('.menu', 'open')" :if="enabled">Toggle</button>"#,
    );
    let view = View::load(&root).unwrap();

    let hidden = render_page_html(&view, "conditional", serde_json::json!({"enabled": false}));
    assert!(!hidden.contains("salt-"), "{hidden}");
    assert!(!root.join("dist").exists());

    let shown = render_page_html(&view, "conditional", serde_json::json!({"enabled": true}));
    let src = salt_script_src(&shown).expect("salt script tag");
    assert!(
        root.join("dist")
            .join(src.trim_start_matches('/'))
            .is_file()
    );
}

#[test]
fn runtime_page_bridge_links_and_stream_include_bridge_runtimes() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(&root, "bridge", r#"<a href="/about" :bridge>About</a>"#);
    write_salt_page(&root, "stream", r#"<div :bridge-stream="/events"></div>"#);
    let view = View::load(&root).unwrap();

    let bridge_html = render_page_html(&view, "bridge", serde_json::json!({}));
    let bridge_src = salt_script_src(&bridge_html).expect("bridge salt script tag");
    let bridge_name = bridge_src.trim_start_matches('/');
    let bridge_bundle = std::fs::read_to_string(root.join("dist").join(bridge_name)).unwrap();
    assert!(
        bridge_bundle.contains("mountBridgeLinks"),
        "{bridge_bundle}"
    );
    assert!(
        bridge_bundle.contains("X-Insular-Bridge"),
        "{bridge_bundle}"
    );
    assert!(
        bridge_bundle.contains("data-insular-bridge-link"),
        "{bridge_bundle}"
    );

    let stream_html = render_page_html(&view, "stream", serde_json::json!({}));
    let stream_src = salt_script_src(&stream_html).expect("stream salt script tag");
    let stream_name = stream_src.trim_start_matches('/');
    let stream_bundle = std::fs::read_to_string(root.join("dist").join(stream_name)).unwrap();
    assert!(
        stream_bundle.contains("mountBridgeStreams"),
        "{stream_bundle}"
    );
    assert!(
        stream_bundle.contains("data-insular-bridge-stream"),
        "{stream_bundle}"
    );
}

#[test]
fn runtime_fragments_never_get_salt_script() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(&root, "salt", SALT_PAGE);
    std::fs::write(root.join("components/toggle.html"), SALT_PAGE).unwrap();
    let view = View::load(&root).unwrap();

    let fragment = view
        .render_component("toggle", serde_json::json!({}))
        .unwrap();
    let fragment_html = insular::render_nodes(&fragment.nodes);
    assert!(
        fragment_html.contains("data-insular-salt-click"),
        "{fragment_html}"
    );
    assert!(!fragment_html.contains("<script"), "{fragment_html}");
    assert!(!root.join("dist").exists());

    let raw = Fragment::from_template(&view, "salt", serde_json::json!({})).unwrap();
    let raw_html = insular::render_nodes(&raw.nodes);
    assert!(!raw_html.contains("<script"), "{raw_html}");
    assert!(!root.join("dist").exists());
}

#[tokio::test]
async fn page_or_fragment_fragment_branch_never_gets_salt_script() {
    use ::axum::response::IntoResponse;

    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(&root, "salt", SALT_PAGE);
    std::fs::write(root.join("components/toggle.html"), SALT_PAGE).unwrap();
    let view = View::load(&root).unwrap();

    let fragment = view
        .render_component("toggle", serde_json::json!({}))
        .unwrap();
    let variant: PageOrFragment = fragment.into();
    let response = variant.into_response();
    let body = ::axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8_lossy(&body);

    assert!(!html.contains("<script"), "{html}");
    assert!(!root.join("dist").exists());
}

fn component_page_fixture(root: &std::path::Path) {
    std::fs::write(
        root.join("layouts/application.html"),
        r#"<link rel="insular-import" href="../components/banner.html"><html><body><banner></banner><slot></slot></body></html>"#,
    )
    .unwrap();
    std::fs::write(
        root.join("components/banner.html"),
        "<header>banner</header>",
    )
    .unwrap();
    std::fs::write(root.join("components/banner.js"), "console.log('banner');").unwrap();
    std::fs::write(root.join("components/plain.html"), "<span>plain</span>").unwrap();
    std::fs::write(
        root.join("components/counter.html"),
        "<button>counter</button>",
    )
    .unwrap();
    std::fs::write(
        root.join("components/counter.ts"),
        "const label: string = 'counter'; console.log(label);",
    )
    .unwrap();
    std::fs::write(
        root.join("pages/component.html"),
        r#"<link rel="insular-import" href="../components/counter.html"><link rel="insular-import" href="../components/plain.html"><counter></counter><plain></plain>"#,
    )
    .unwrap();
}

#[test]
fn runtime_page_links_page_and_layout_component_scripts_before_body_end() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    component_page_fixture(&root);
    write_manifest(
        &root,
        r#"{
            "/components/counter.js": "/components/counter.a1b2c3d4.js",
            "/components/banner.js": "/components/banner.55667788.js"
        }"#,
    );

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "component", serde_json::json!({}));

    let counter_tag = r#"<script type="module" src="/components/counter.a1b2c3d4.js"></script>"#;
    let banner_tag = r#"<script type="module" src="/components/banner.55667788.js"></script>"#;
    let body_end = html.find("</body>").unwrap();
    let counter_at = html.find(counter_tag).expect("counter script tag");
    let banner_at = html.find(banner_tag).expect("banner script tag");
    assert!(counter_at < body_end, "{html}");
    assert!(banner_at < body_end, "{html}");
    assert!(!html.contains("/components/plain"), "{html}");
}

#[test]
fn runtime_fragments_never_get_component_scripts() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    component_page_fixture(&root);
    write_manifest(
        &root,
        r#"{"/components/counter.js": "/components/counter.a1b2c3d4.js"}"#,
    );

    let view = View::load(&root).unwrap();
    let fragment = view
        .render_component("counter", serde_json::json!({}))
        .unwrap();
    let fragment_html = insular::render_nodes(&fragment.nodes);
    assert!(fragment_html.contains("counter"), "{fragment_html}");
    assert!(!fragment_html.contains("<script"), "{fragment_html}");

    let raw = Fragment::from_template(&view, "component", serde_json::json!({})).unwrap();
    let raw_html = insular::render_nodes(&raw.nodes);
    assert!(raw_html.contains("counter"), "{raw_html}");
    assert!(!raw_html.contains("<script"), "{raw_html}");
}

#[test]
fn runtime_page_with_component_script_survives_missing_manifest_and_dist() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    component_page_fixture(&root);
    std::fs::remove_dir_all(root.join("dist")).ok();

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "component", serde_json::json!({}));

    let tag = r#"<script type="module" src="/components/counter.js"></script>"#;
    let tag_at = html.find(tag).expect("logical component script tag");
    let body_end = html.find("</body>").unwrap();
    assert!(tag_at < body_end, "{html}");
    assert!(html.contains(r#"src="/components/banner.js""#), "{html}");
    assert!(!root.join("dist").exists());
}

#[test]
fn component_scripts_and_salt_scripts_coexist_before_body_end() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    component_page_fixture(&root);
    std::fs::write(
        root.join("pages/component.html"),
        r#"<link rel="insular-import" href="../components/counter.html"><counter></counter><button @click="toggle('.menu', 'open')">Toggle</button><div class="menu"></div>"#,
    )
    .unwrap();
    write_manifest(
        &root,
        r#"{"/components/counter.js": "/components/counter.a1b2c3d4.js"}"#,
    );

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "component", serde_json::json!({}));
    let component_at = html
        .find(r#"<script type="module" src="/components/counter.a1b2c3d4.js"></script>"#)
        .expect("component script tag");
    let salt_src = salt_script_src(&html).expect("salt script tag");
    let salt_at = html
        .find(&format!(
            r#"<script type="module" src="{salt_src}"></script>"#
        ))
        .expect("salt script tag in html");
    let body_end = html.find("</body>").unwrap();

    assert!(component_at < body_end, "{html}");
    assert!(salt_at < body_end, "{html}");
}

#[test]
fn development_reload_and_salt_scripts_coexist() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_salt_page(&root, "salt", SALT_PAGE);
    let view = View::load(&root)
        .unwrap()
        .with_environment(crate::config::Environment::Development);

    let html = render_page_html(&view, "salt", serde_json::json!({}));
    let salt_src = salt_script_src(&html).expect("salt script tag");
    let body_end = html.find("</body>").unwrap();
    let reload_at = html.find("data-peninsular-reload").unwrap();
    let salt_at = html.find(&format!(r#"src="{salt_src}""#)).unwrap();

    assert!(reload_at < body_end, "{html}");
    assert!(salt_at < body_end, "{html}");
}

fn write_tsx_manifest(root: &std::path::Path, template: &str) {
    let dist = root.join("dist/tsx");
    std::fs::create_dir_all(&dist).unwrap();
    let manifest = serde_json::json!({
        "schemaVersion": 1,
        "components": [{
            "source": "tsx-card.tsx",
            "template": template,
            "manifest": {
                "name": "tsx-card",
                "export": "TsxCard",
                "state": {"initial": {"kind": "idle"}, "variants": []}
            }
        }]
    });
    std::fs::write(dist.join("components.json"), manifest.to_string()).unwrap();
}

fn tsx_fixture() -> tempfile::TempDir {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(
        root.join("components/tsx-card.tsx"),
        "export const TsxCard = {};",
    )
    .unwrap();
    std::fs::write(
        root.join("pages/tsx-page.html"),
        r#"<link rel="insular-import" href="../components/tsx-card.tsx"><section><tsx-card label="Hi"></tsx-card></section>"#,
    )
    .unwrap();
    dir
}

#[test]
fn runtime_pages_and_fragments_render_precompiled_tsx_components() {
    let dir = tsx_fixture();
    let root = dir.path().join("views");
    write_tsx_manifest(&root, r#"<p class="tsx-card">{{ label }}</p>"#);

    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "tsx-page", serde_json::json!({"title": "TSX"}));
    assert!(
        html.contains(r#"<p class="tsx-card" data-insular-component="tsx-card">Hi</p>"#),
        "{html}"
    );

    let fragment = view
        .render_component("tsx-card", serde_json::json!({"label": "New"}))
        .unwrap();
    let fragment_html = insular::render_nodes(&fragment.nodes);
    assert_eq!(fragment_html, r#"<p class="tsx-card">New</p>"#);
}

#[test]
fn development_refreshes_precompiled_tsx_templates() {
    let dir = tsx_fixture();
    let root = dir.path().join("views");
    write_tsx_manifest(&root, r#"<p class="v1">{{ label }}</p>"#);
    let view = View::load(&root)
        .unwrap()
        .with_environment(crate::config::Environment::Development);

    let first = render_page_html(&view, "tsx-page", serde_json::json!({"title": "TSX"}));
    assert!(
        first.contains(r#"<p class="v1" data-insular-component="tsx-card">Hi</p>"#),
        "{first}"
    );

    write_tsx_manifest(&root, r#"<p class="version-two">{{ label }}</p>"#);
    let second = render_page_html(&view, "tsx-page", serde_json::json!({"title": "TSX"}));
    assert!(
        second.contains(r#"<p class="version-two" data-insular-component="tsx-card">Hi</p>"#),
        "{second}"
    );
}

#[test]
fn runtime_tsx_components_render_initial_state_and_explicit_state_wins() {
    let dir = tsx_fixture();
    let root = dir.path().join("views");
    write_tsx_manifest(
        &root,
        r#"<p class="tsx-card">{{ state.kind }}:{{ label }}</p>"#,
    );
    let view = View::load(&root).unwrap();

    let html = render_page_html(&view, "tsx-page", serde_json::json!({"title": "TSX"}));
    assert!(html.contains("idle:Hi"), "{html}");

    let fragment = view
        .render_component("tsx-card", serde_json::json!({"label": "New"}))
        .unwrap();
    assert_eq!(
        insular::render_nodes(&fragment.nodes),
        r#"<p class="tsx-card">idle:New</p>"#
    );

    let explicit = view
        .render_component(
            "tsx-card",
            serde_json::json!({"label": "New", "state": {"kind": "editing"}}),
        )
        .unwrap();
    assert_eq!(
        insular::render_nodes(&explicit.nodes),
        r#"<p class="tsx-card">editing:New</p>"#
    );
}

#[test]
fn runtime_islands_inject_assets_and_bootstrap() {
    let dir = tsx_fixture();
    let root = dir.path().join("views");
    std::fs::create_dir_all(root.join("dist/islands")).unwrap();
    std::fs::write(root.join("dist/islands/tsx-card.css"), ".card {}").unwrap();
    std::fs::write(
        root.join("pages/island-page.html"),
        r#"<link rel="insular-import" href="../components/tsx-card.tsx"><section><tsx-card :island="tsx-card" label="Hi"></tsx-card></section>"#,
    )
    .unwrap();
    write_tsx_manifest(
        &root,
        r#"<p class="tsx-card">{{ state.kind }}:{{ label }}</p>"#,
    );
    let view = View::load(&root).unwrap();

    let html = render_page_html(&view, "island-page", serde_json::json!({"title": "Island"}));
    assert!(html.contains(r#"data-insular-island="tsx-card""#), "{html}");
    assert!(
        html.contains(r#"&quot;kind&quot;:&quot;idle&quot;"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<link rel="stylesheet" href="/islands/tsx-card.css">"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<script type="module" src="/islands/tsx-card.js"></script>"#),
        "{html}"
    );
    assert!(
        html.contains(r#""@insular/runtime": "/islands/runtime.js""#),
        "{html}"
    );
    assert!(
        html.contains("mountAll(document, document, \"/islands/\")"),
        "{html}"
    );

    let manifest = AssetManifest::default();
    assert_eq!(
        manifest.resolve_request_path("/islands/runtime.js"),
        Some("islands/runtime.js".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/islands/tsx-card.css"),
        Some("islands/tsx-card.css".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/islands/"), None);
    assert_eq!(manifest.resolve_request_path("/islands/../secret"), None);
}

const MOTION_PAGE: &str = r#"<link rel="insular-import" href="insular:motion"><motion as="div" initial="{{ { opacity: 0 } }}" animate="{{ { opacity: 1 } }}"><p>{{ label }}</p></motion>"#;

fn write_motion_page(root: &std::path::Path) {
    std::fs::write(root.join("pages/motion.html"), MOTION_PAGE).unwrap();
}

fn motion_script_src(html: &str) -> &str {
    let marker = "src=\"/motion-";
    let start = html.find(marker).expect("motion bundle script") + "src=\"/".len();
    let end = html[start..].find('"').expect("script src end") + start;

    &html[start..end]
}

#[test]
fn runtime_page_emits_stylesheet_motion_rules_safety_styles_and_bundle() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_motion_page(&root);

    let view = View::load(&root).unwrap();
    let html = render_page_html(
        &view,
        "motion",
        serde_json::json!({"title": "Motion", "label": "Hi"}),
    );

    assert!(html.contains("data-insular-motion-style=\""), "{html}");
    assert!(!html.contains(r#"style="opacity:0""#), "{html}");
    assert!(html.contains("<style data-insular-motion-rules>"), "{html}");
    assert!(html.contains("[data-insular-motion-style=\""), "{html}");
    assert!(html.contains("{opacity:0}"), "{html}");
    assert!(html.contains("data-insular-motion-styles"), "{html}");
    assert!(html.contains("<noscript><style>"), "{html}");

    let rules_pos = html.find("data-insular-motion-rules").unwrap();
    let head_end = html.find("</head>").unwrap();
    let author_pos = html.find("rel=\"stylesheet\"").unwrap();
    assert!(rules_pos < head_end, "{html}");
    assert!(rules_pos < author_pos, "{html}");

    let src = motion_script_src(&html);
    assert!(src.starts_with("motion-") && src.ends_with(".js"), "{src}");
    assert!(src.len() == "motion-".len() + 16 + ".js".len(), "{src}");
    assert!(
        root.join("dist").join(src).is_file(),
        "missing bundle {src}"
    );

    let manifest = AssetManifest::default();
    assert_eq!(
        manifest.resolve_request_path(&format!("/{src}")),
        Some(src.to_string())
    );
}

#[test]
fn runtime_page_honors_inline_motion_style_mode() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(
        root.join("insular.json"),
        r#"{"layout": "application", "motion": {"styles": "inline"}}"#,
    )
    .unwrap();
    write_motion_page(&root);

    let view = View::load(&root).unwrap();
    let html = render_page_html(
        &view,
        "motion",
        serde_json::json!({"title": "Motion", "label": "Hi"}),
    );

    assert!(html.contains(r#"style="opacity:0""#), "{html}");
    assert!(!html.contains("data-insular-motion-style=\""), "{html}");
    assert!(!html.contains("data-insular-motion-rules"), "{html}");
    assert!(html.contains("data-insular-motion-styles"), "{html}");
    assert!(html.contains("src=\"/motion-"), "{html}");
}

#[test]
fn runtime_page_without_motion_emits_no_motion_assets() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    let view = View::load(&root).unwrap();
    let html = render_page_html(&view, "hello", serde_json::json!({"title": "Hello"}));

    assert!(!html.contains("data-insular-motion"), "{html}");
    assert!(!html.contains("src=\"/motion-"), "{html}");
    assert!(!root.join("dist").exists());
}

#[test]
fn runtime_component_fragment_follows_motion_style_mode() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    std::fs::write(
        root.join("components/motion-box.html"),
        r#"<link rel="insular-import" href="insular:motion"><motion as="div" initial="{{ { opacity: 0 } }}" animate="{{ { opacity: 1 } }}"><slot></slot></motion>"#,
    )
    .unwrap();

    let view = View::load(&root).unwrap();
    let fragment = view
        .render_component("motion-box", serde_json::json!({}))
        .unwrap();
    let html = insular::render_nodes(&fragment.nodes);
    assert!(html.contains("data-insular-motion-style=\""), "{html}");
    assert!(!html.contains("data-insular-motion-rules"), "{html}");
    assert!(!html.contains("data-insular-motion-styles"), "{html}");

    std::fs::write(
        root.join("insular.json"),
        r#"{"layout": "application", "motion": {"styles": "inline"}}"#,
    )
    .unwrap();
    let view = View::load(&root).unwrap();
    let fragment = view
        .render_component("motion-box", serde_json::json!({}))
        .unwrap();
    let html = insular::render_nodes(&fragment.nodes);
    assert!(html.contains(r#"style="opacity:0""#), "{html}");
    assert!(!html.contains("data-insular-motion-style=\""), "{html}");
}

#[test]
fn runtime_page_reports_motion_bundle_write_failure() {
    let dir = views_fixture();
    let root = dir.path().join("views");
    write_motion_page(&root);
    std::fs::write(root.join("dist"), "not a directory").unwrap();

    let view = View::load(&root).unwrap();
    let err = view
        .render_page(
            "motion",
            serde_json::json!({"title": "Motion", "label": "Hi"}),
        )
        .unwrap_err();

    assert!(matches!(err, ViewError::AssetWrite { .. }));
    assert!(err.to_string().contains("asset write error"));
}
