//! Page prop assembly and URL metadata for runtime rendering.

use std::collections::BTreeMap;
use std::path::Path;

use insular::insular_core::json;
use insular::{Diagnostic, Props, Value, ViewEngine, ViewEngineError};

use super::ViewError;

/// Assemble the props bag for a page render.
pub fn page_props(
    engine: &ViewEngine,
    page_relative: &Path,
    caller_props: &Props,
) -> Result<Props, ViewError> {
    reject_reserved_props(page_relative, caller_props)?;

    let mut page_map = BTreeMap::new();
    page_map.insert("path".to_string(), Value::from(posix_path(page_relative)));
    page_map.insert(
        "url".to_string(),
        Value::from(page_url(page_relative, url_style_is_file(engine))),
    );
    let page = Value::Map(page_map);

    let sidecar = engine
        .pages()
        .get(page_relative)
        .and_then(|entry| entry.sidecar.as_deref());
    let mut props = merge_props(engine, sidecar, page.clone(), page_relative)?;

    for (key, value) in caller_props {
        props.insert(key.clone(), value.clone());
    }

    props.insert("page".to_string(), page);
    Ok(props)
}

fn merge_props(
    engine: &ViewEngine,
    sidecar: Option<&str>,
    page: Value,
    page_path: &Path,
) -> Result<Props, ViewError> {
    let mut props = Props::new();
    props.insert("site".to_string(), engine.config().site.clone());

    for (stem, source) in engine.data() {
        if is_reserved(stem) {
            return Err(diagnostic_error(
                page_path,
                format!("`data `{stem}` uses reserved prop name `{stem}`"),
            ));
        }
        let value = decode_json(source, page_path)?;
        props.insert(stem.clone(), value);
    }

    let mut collections = BTreeMap::new();
    for (name, records) in engine.collections() {
        collections.insert(name.clone(), Value::List(records.clone()));
    }
    props.insert("collections".to_string(), Value::Map(collections));

    if let Some(source) = sidecar {
        let value = decode_json(source, page_path)?;
        let Value::Map(map) = value else {
            return Err(diagnostic_error(
                page_path,
                format!("`sidecar `{}` must be a JSON object", page_path.display()),
            ));
        };
        for (key, value) in map {
            if is_reserved(&key) {
                return Err(diagnostic_error(
                    page_path,
                    format!(
                        "`sidecar `{}` uses reserved prop name `{key}`",
                        page_path.display()
                    ),
                ));
            }
            if key == "layout" {
                continue;
            }
            props.insert(key, value);
        }
    }

    props.insert("page".to_string(), page);
    Ok(props)
}

fn reject_reserved_props(page_path: &Path, caller_props: &Props) -> Result<(), ViewError> {
    for name in ["site", "page", "collections"] {
        if caller_props.contains_key(name) {
            return Err(diagnostic_error(
                page_path,
                format!("reserved prop name `{name}` cannot be supplied by caller"),
            ));
        }
    }

    Ok(())
}

fn is_reserved(name: &str) -> bool {
    matches!(name, "site" | "page" | "collections")
}

fn decode_json(source: &str, page_path: &Path) -> Result<Value, ViewError> {
    json::decode(source).map_err(|err| diagnostic_error(page_path, format!("JSON error: {err}")))
}

/// Build a view error from one diagnostic at the start of `page_path`.
pub(super) fn diagnostic_error(page_path: &Path, message: impl Into<String>) -> ViewError {
    ViewEngineError::Diagnostics(vec![Diagnostic::new(page_path, 1, 1, message)]).into()
}

fn url_style_is_file(engine: &ViewEngine) -> bool {
    // `insular` keeps `UrlStyle` inside its private runtime module when the
    // `site` feature is off; its Debug name is the reachable discriminator.
    format!("{:?}", engine.config().url_style) == "File"
}

fn page_url(page_relative: &Path, url_style_file: bool) -> String {
    let relative = page_relative
        .strip_prefix("pages")
        .or_else(|_| page_relative.strip_prefix("content"))
        .unwrap_or(page_relative);
    let relative_str = posix_path(relative);
    let relative_str = relative_str.trim_start_matches('/');
    let file_name = Path::new(relative_str).file_name().and_then(|s| s.to_str());

    if relative_str == "404.html" {
        return "/404.html".to_string();
    }

    if url_style_file {
        return match relative_str {
            "index.html" => "/".to_string(),
            other => match other.strip_suffix(".md") {
                Some(stem) => format!("/{stem}.html"),
                None => format!("/{other}"),
            },
        };
    }

    if file_name == Some("index.html") {
        format!("/{}", relative_str.strip_suffix("index.html").unwrap_or(""))
    } else if let Some(stem) = relative_str.strip_suffix(".html") {
        format!("/{stem}/")
    } else if let Some(stem) = relative_str.strip_suffix(".md") {
        format!("/{stem}/")
    } else {
        format!("/{relative_str}/")
    }
}

fn posix_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests;
