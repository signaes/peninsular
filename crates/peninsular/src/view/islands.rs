//! Island asset injection for runtime-rendered full pages.
//!
//! The insular site build emits island modules under `dist/islands/`. Runtime
//! pages that contain `data-insular-island` markers need the same import map,
//! CSS links, module scripts and mount call the static build injects.

use std::borrow::Cow;
use std::collections::BTreeSet;

use insular::view_engine::metadata_from_nodes;

use super::View;

const BASE_PATH: &str = "/islands/";

/// Inject island CSS links and module scripts into a full page.
///
/// Fragments never call this; pages without island markers keep their tree
/// untouched. CSS links are emitted when the build produced a matching
/// `<name>.css` file under `dist/islands/`.
pub(crate) fn inject_island_assets(view: &View, nodes: Vec<mrk::Node>) -> Vec<mrk::Node> {
    let names = metadata_from_nodes(&nodes).islands;
    if names.is_empty() {
        return nodes;
    }

    let with_css = names
        .iter()
        .filter(|name| {
            view.root()
                .join("dist")
                .join("islands")
                .join(format!("{name}.css"))
                .is_file()
        })
        .cloned()
        .collect::<BTreeSet<_>>();

    let mut head_nodes = vec![import_map()];
    head_nodes.extend(with_css.iter().map(|name| stylesheet(name)));
    let mut body_nodes: Vec<mrk::Node> = names
        .iter()
        .map(|name| script_module(&format!("{BASE_PATH}{name}.js")))
        .collect();
    body_nodes.push(mount_script());

    let mut nodes = nodes;
    if !insert_into_head(&mut nodes, &head_nodes) {
        nodes.splice(0..0, head_nodes);
    }
    if !append_to_body(&mut nodes, &body_nodes) {
        nodes.extend(body_nodes);
    }
    nodes
}

fn import_map() -> mrk::Node {
    let source = format!(
        "\n{{\n  \"imports\": {{\n    \"@insular/runtime\": \"{BASE_PATH}runtime.js\"\n  }}\n}}\n"
    );
    mrk::Node::Element(mrk::Element {
        name: "script".into(),
        attributes: vec![mrk::attr("type").value("importmap")],
        children: vec![mrk::Node::Raw(Cow::Owned(source))],
    })
}

fn stylesheet(name: &str) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: "link".into(),
        attributes: vec![
            mrk::attr("rel").value("stylesheet"),
            mrk::attr("href").value(format!("{BASE_PATH}{name}.css")),
        ],
        children: Vec::new(),
    })
}

fn script_module(src: &str) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: "script".into(),
        attributes: vec![
            mrk::attr("type").value("module"),
            mrk::attr("src").value(src.to_string()),
        ],
        children: Vec::new(),
    })
}

fn mount_script() -> mrk::Node {
    let source = format!(
        "\n  import {{ mountAll }} from \"@insular/runtime\";\n  mountAll(document, document, \"{BASE_PATH}\");\n"
    );
    mrk::Node::Element(mrk::Element {
        name: "script".into(),
        attributes: vec![mrk::attr("type").value("module")],
        children: vec![mrk::Node::Raw(Cow::Owned(source))],
    })
}

fn insert_into_head(nodes: &mut [mrk::Node], inserts: &[mrk::Node]) -> bool {
    for node in nodes {
        let mrk::Node::Element(el) = node else {
            continue;
        };
        if el.name.as_str().eq_ignore_ascii_case("head") {
            el.children.extend(inserts.iter().cloned());
            return true;
        }
        if insert_into_head(&mut el.children, inserts) {
            return true;
        }
    }
    false
}

fn append_to_body(nodes: &mut [mrk::Node], inserts: &[mrk::Node]) -> bool {
    for node in nodes {
        let mrk::Node::Element(el) = node else {
            continue;
        };
        if el.name.as_str().eq_ignore_ascii_case("body") {
            el.children.extend(inserts.iter().cloned());
            return true;
        }
        if append_to_body(&mut el.children, inserts) {
            return true;
        }
    }
    false
}
