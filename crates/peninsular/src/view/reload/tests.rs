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
            element("head", vec![element("title", vec![])]),
            element("body", vec![element("main", vec![])]),
        ],
    )]
}

#[test]
fn inject_reload_script_is_noop_when_disabled() {
    let nodes = page_tree();

    let out = inject_reload_script(nodes.clone(), false);

    assert_eq!(out, nodes);
}

#[test]
fn inject_reload_script_appends_before_body_end_when_enabled() {
    let html = insular::render_nodes(&inject_reload_script(page_tree(), true));

    assert!(html.contains(RELOAD_ENDPOINT), "{html}");
    assert!(html.contains("location.reload()"), "{html}");
    assert!(html.contains("<script data-peninsular-reload>"), "{html}");
    assert!(html.ends_with("</script></body></html>"), "{html}");
}

#[test]
fn inject_reload_script_ignores_trees_without_body() {
    let nodes = vec![element("div", vec![])];

    let out = inject_reload_script(nodes.clone(), true);

    assert_eq!(out, nodes);
}

#[test]
fn inject_reload_script_skips_existing_marked_script() {
    let first = inject_reload_script(page_tree(), true);
    let second = inject_reload_script(first.clone(), true);

    assert_eq!(second, first);
    assert_eq!(
        insular::render_nodes(&second)
            .matches(RELOAD_MARKER)
            .count(),
        1
    );
}
