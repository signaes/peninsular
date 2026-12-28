//! Runtime salt bundle generation and script injection for full pages.

use std::path::Path;

use insular::salt_assets::{bundle_name, generate_bundle, inject_salt_script_nodes};
use insular::view_engine::metadata_from_nodes;

use super::{View, ViewError};

/// Collect salt usage from rendered nodes, write the page's tree-shaken bundle
/// under `<views root>/dist/`, and inject its script tag into full pages.
///
/// Pages without salt usage keep the rendered tree untouched and write no
/// bundle.
pub(crate) fn inject_salt_script(
    view: &View,
    nodes: Vec<mrk::Node>,
) -> Result<Vec<mrk::Node>, ViewError> {
    let usage = metadata_from_nodes(&nodes).salt;

    if usage.is_empty() {
        return Ok(nodes);
    }

    let name = bundle_name(&usage);
    let bundle = generate_bundle(&usage);
    write_bundle(&view.root().join("dist"), &name, &bundle)?;

    let src = format!("/{name}");

    Ok(inject_salt_script_nodes(&nodes, &usage, &src))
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

#[cfg(test)]
mod tests;
