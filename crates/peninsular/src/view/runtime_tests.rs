use super::*;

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

    let nodes =
        super::render::render_page(&view, "hello", &props, Some(Some("application"))).unwrap();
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
