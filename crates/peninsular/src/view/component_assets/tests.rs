use super::*;

fn element(name: &str, children: Vec<mrk::Node>) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: name.to_string().into(),
        attributes: Vec::new(),
        children,
    })
}

fn page_tree() -> Vec<mrk::Node> {
    vec![element(
        "html",
        vec![
            element("head", vec![]),
            element("body", vec![element("main", vec![])]),
        ],
    )]
}

#[test]
fn inject_component_scripts_is_noop_without_urls() {
    let nodes = page_tree();

    let out = inject_component_scripts(nodes.clone(), &[]);

    assert_eq!(out, nodes);
}

#[test]
fn inject_component_scripts_appends_module_scripts_before_body_end() {
    let urls = vec![
        "/components/alpha.1111.js".to_string(),
        "/components/nested/beta.2222.js".to_string(),
    ];

    let html = insular::render_nodes(&inject_component_scripts(page_tree(), &urls));

    assert!(
        html.contains(
            r#"<script type="module" src="/components/alpha.1111.js"></script><script type="module" src="/components/nested/beta.2222.js"></script></body>"#
        ),
        "{html}"
    );
}

#[test]
fn inject_component_scripts_falls_back_to_top_level_without_body() {
    let nodes = vec![element("main", vec![])];
    let urls = vec!["/components/alpha.1111.js".to_string()];

    let html = insular::render_nodes(&inject_component_scripts(nodes, &urls));

    assert!(
        html.contains(
            r#"<main></main><script type="module" src="/components/alpha.1111.js"></script>"#
        ),
        "{html}"
    );
}

#[test]
fn inject_component_scripts_ignores_non_element_nodes_and_finds_nested_body() {
    let nodes = vec![
        mrk::Node::Text("before".into()),
        element("div", vec![element("body", vec![])]),
    ];
    let urls = vec!["/components/alpha.1111.js".to_string()];

    let html = insular::render_nodes(&inject_component_scripts(nodes, &urls));

    assert!(html.contains(r#"<body><script type="module""#), "{html}");
}

fn component_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("views");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("layouts")).unwrap();
    std::fs::create_dir_all(root.join("components/nested")).unwrap();
    std::fs::create_dir_all(root.join("dist")).unwrap();
    std::fs::write(root.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        root.join("layouts/application.html"),
        r#"<link rel="insular-import" href="../components/nested/beta.html"><html><body><beta></beta><slot></slot></body></html>"#,
    )
    .unwrap();
    std::fs::write(
        root.join("pages/page.html"),
        r#"<link rel="insular-import" href="../components/alpha.html"><alpha></alpha>"#,
    )
    .unwrap();
    std::fs::write(root.join("components/alpha.html"), "<span>alpha</span>").unwrap();
    std::fs::write(root.join("components/alpha.js"), "console.log('alpha');").unwrap();
    std::fs::write(root.join("components/nested/beta.html"), "<i>beta</i>").unwrap();
    std::fs::write(
        root.join("components/nested/beta.ts"),
        "const beta: number = 1;",
    )
    .unwrap();
    std::fs::write(
        root.join("dist/assets.json"),
        r#"{
            "/components/alpha.js": "/components/alpha.1111.js",
            "/components/nested/beta.js": "/components/nested/beta.2222.js"
        }"#,
    )
    .unwrap();
    dir
}

#[test]
fn component_script_urls_resolve_page_and_layout_components_through_manifest() {
    let dir = component_fixture();
    let root = dir.path().join("views");
    let view = View::load(&root).unwrap();
    let page = Template::parse_page_file(&root.join("pages/page.html"))
        .unwrap()
        .template;
    let layout = Template::parse_file(&root.join("layouts/application.html")).unwrap();

    let urls = component_script_urls(&view, &page, Some(&layout));

    assert_eq!(
        urls,
        vec![
            "/components/alpha.1111.js".to_string(),
            "/components/nested/beta.2222.js".to_string(),
        ]
    );
}

#[test]
fn component_script_urls_keep_logical_paths_without_manifest() {
    let dir = component_fixture();
    let root = dir.path().join("views");
    std::fs::remove_file(root.join("dist/assets.json")).unwrap();
    let view = View::load(&root).unwrap();
    let page = Template::parse_page_file(&root.join("pages/page.html"))
        .unwrap()
        .template;
    let layout = Template::parse_file(&root.join("layouts/application.html")).unwrap();

    let urls = component_script_urls(&view, &page, Some(&layout));

    assert_eq!(
        urls,
        vec![
            "/components/alpha.js".to_string(),
            "/components/nested/beta.js".to_string(),
        ]
    );
}
