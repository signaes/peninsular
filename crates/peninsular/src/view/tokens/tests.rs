use super::*;

fn element(name: &str, children: Vec<mrk::Node>) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: name.to_string().into(),
        attributes: Vec::new(),
        children,
    })
}

#[test]
fn inject_tokens_link_is_noop_without_tokens_url() {
    let nodes = vec![element("html", vec![element("head", vec![])])];

    let out = inject_tokens_link(nodes.clone(), None);

    assert_eq!(out, nodes);
}

#[test]
fn inject_tokens_link_inserts_first_in_head() {
    let nodes = vec![element(
        "html",
        vec![element("head", vec![element("title", vec![])])],
    )];

    let out = inject_tokens_link(nodes, Some("/insular-tokens.css"));
    let html = insular::render_nodes(&out);

    assert!(html.contains(r#"<head><link rel="stylesheet" href="/insular-tokens.css"><title"#));
}

#[test]
fn inject_tokens_link_skips_existing_link() {
    let link = mrk::Node::Element(mrk::Element {
        name: "link".into(),
        attributes: vec![
            mrk::attr("rel").value("stylesheet"),
            mrk::attr("href").value("/insular-tokens.css"),
        ],
        children: Vec::new(),
    });
    let nodes = vec![element("html", vec![element("head", vec![link])])];

    let out = inject_tokens_link(nodes.clone(), Some("/insular-tokens.css"));

    assert_eq!(out, nodes);
}

#[test]
fn inject_tokens_link_ignores_trees_without_head() {
    let nodes = vec![element("html", vec![element("body", vec![])])];

    let out = inject_tokens_link(nodes.clone(), Some("/insular-tokens.css"));

    assert_eq!(out, nodes);
}
