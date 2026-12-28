//! Component script URL resolution and script tag injection for full pages.

use insular::Template;
use insular::component_assets::plan_page_assets;

use super::{AssetManifest, View};

/// Resolve the component JavaScript URLs used by a page and optional layout.
///
/// The component usage is discovered through insular's public component asset
/// planning API, so nested components and slot content are included and
/// island components are excluded. Each logical `/components/<stem>.js` URL is
/// resolved through the runtime asset manifest.
pub(crate) fn component_script_urls(
    view: &View,
    page: &Template,
    layout: Option<&Template>,
) -> Vec<String> {
    let components_root = view.root().join("components");
    let plan = plan_page_assets(page, layout, &components_root);
    let manifest = view.manifest();

    resolve_script_urls(&manifest, &plan)
}

fn resolve_script_urls(
    manifest: &AssetManifest,
    plan: &insular::component_assets::ComponentAssetPlan,
) -> Vec<String> {
    plan.js
        .values()
        .map(|asset| manifest.resolve_component(&asset.logical_url))
        .collect()
}

/// Inject `<script type="module" src="..."></script>` tags before `</body>`.
///
/// The script elements are appended as the last children of the first `<body>`
/// element found in the tree. When the tree has no `<body>` element they are
/// appended at the end of the top-level node list.
pub(crate) fn inject_component_scripts(nodes: Vec<mrk::Node>, urls: &[String]) -> Vec<mrk::Node> {
    if urls.is_empty() {
        return nodes;
    }

    let mut nodes = nodes;
    let scripts: Vec<mrk::Node> = urls.iter().map(|url| component_script(url)).collect();

    if !append_scripts_to_body(&mut nodes, &scripts) {
        nodes.extend(scripts);
    }

    nodes
}

fn component_script(src: &str) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: "script".into(),
        attributes: vec![
            mrk::attr("type").value("module"),
            mrk::attr("src").value(src.to_string()),
        ],
        children: Vec::new(),
    })
}

fn append_scripts_to_body(nodes: &mut [mrk::Node], scripts: &[mrk::Node]) -> bool {
    for node in nodes {
        let mrk::Node::Element(el) = node else {
            continue;
        };

        if el.name.as_str().eq_ignore_ascii_case("body") {
            el.children.extend(scripts.iter().cloned());
            return true;
        }

        if append_scripts_to_body(&mut el.children, scripts) {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests;
