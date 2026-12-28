//! Development live-reload script injection for full pages.

use std::borrow::Cow;

/// SSE endpoint that signals rebuilt assets during development.
pub(crate) const RELOAD_ENDPOINT: &str = "/__peninsular/dev/events";

/// Marker attribute on the injected script element.
const RELOAD_MARKER: &str = "data-peninsular-reload";

/// Inject the development reload script before `</body>` when enabled.
///
/// Full pages carry the script in development; fragments and non-development
/// environments keep the rendered tree untouched.
pub fn inject_reload_script(nodes: Vec<mrk::Node>, enabled: bool) -> Vec<mrk::Node> {
    if !enabled || contains_reload_script(&nodes) {
        return nodes;
    }

    let mut nodes = nodes;
    let script = reload_script();

    insert_before_body_end(&mut nodes, &script);

    nodes
}

fn contains_reload_script(nodes: &[mrk::Node]) -> bool {
    nodes.iter().any(|node| match node {
        mrk::Node::Element(el) => {
            let marked = el.name == "script"
                && el
                    .attributes
                    .iter()
                    .any(|attribute| attribute.key == RELOAD_MARKER);

            marked || contains_reload_script(&el.children)
        }
        _ => false,
    })
}

fn insert_before_body_end(nodes: &mut [mrk::Node], script: &mrk::Node) -> bool {
    for node in nodes {
        let mrk::Node::Element(el) = node else {
            continue;
        };

        if el.name == "body" {
            el.children.push(script.clone());
            return true;
        }

        if insert_before_body_end(&mut el.children, script) {
            return true;
        }
    }

    false
}

fn reload_script() -> mrk::Node {
    let source =
        format!("new EventSource('{RELOAD_ENDPOINT}').onmessage=function(){{location.reload()}};");

    mrk::Node::Element(mrk::Element {
        name: "script".into(),
        attributes: vec![mrk::attr(RELOAD_MARKER)],
        children: vec![mrk::Node::Raw(Cow::Owned(source))],
    })
}

#[cfg(test)]
mod tests;
