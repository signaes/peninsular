//! Runtime motion rule styles, safety styles, and client bundle injection.

use std::path::Path;

use insular::insular_core::template::motion::MotionStyleMode;
use insular::motion_assets::{
    MotionStyles, bundle_name, collect_styles_from_nodes, collect_usage_from_nodes,
    generate_bundle, inject_motion_rule_styles_nodes, inject_motion_script_nodes,
    inject_motion_styles_nodes,
};

use super::{View, ViewError};

/// Inject per-response motion rules, safety styles, and the motion bundle.
///
/// In stylesheet mode the rendered motion declarations become a
/// `<style data-insular-motion-rules>` block inserted as the first child of
/// `<head>`, so author stylesheets linked later override initial values by
/// source order. Pages that use motion also receive the reduced-motion and
/// no-JavaScript safety styles and the tree-shaken `motion-<hash>.js` script;
/// the bundle is written under `<views root>/dist/` like salt bundles. Pages
/// without motion and inline-mode pages keep the tree unchanged apart from the
/// script and safety styles every motion page needs.
pub(crate) fn inject_motion(
    view: &View,
    nodes: Vec<mrk::Node>,
) -> Result<Vec<mrk::Node>, ViewError> {
    let styles = if view.engine().config().motion.styles == MotionStyleMode::Stylesheet {
        collect_styles_from_nodes(&nodes)
    } else {
        MotionStyles::default()
    };
    let nodes = inject_motion_rule_styles_nodes(&nodes, &styles);
    let usage = collect_usage_from_nodes(&nodes);

    if usage.is_empty() {
        return Ok(nodes);
    }

    let nodes = inject_motion_styles_nodes(&nodes);
    let name = bundle_name(&usage);
    let bundle = generate_bundle(&usage);
    write_bundle(&view.root().join("dist"), &name, &bundle)?;

    let src = format!("/{name}");

    Ok(inject_motion_script_nodes(&nodes, &usage, &src))
}

fn write_bundle(dist: &Path, name: &str, bundle: &str) -> Result<(), ViewError> {
    let path = dist.join(name);

    std::fs::create_dir_all(dist)
        .and_then(|()| std::fs::write(&path, bundle))
        .map_err(|err| ViewError::AssetWrite {
            path: path.display().to_string(),
            message: err.to_string(),
        })
}
