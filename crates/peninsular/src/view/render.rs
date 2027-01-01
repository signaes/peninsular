//! Runtime template rendering with manifest-aware expression functions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use insular::insular_core::template::Aliases;
use insular::insular_core::template::motion::MotionStyleMode;
use insular::insular_core::template::render::Context;
use insular::{Diagnostic, PageAnalysis, Props, Slots, Template, ViewEngine, ViewEngineError};

use super::functions::ViewFunctions;
use super::props::{diagnostic_error, page_props};
use super::tsx::TsxManifest;
use super::{View, ViewError};

/// Diagnostic when a page has named slot fillers but no layout is selected.
const ORPHAN_NAMED_SLOT_MESSAGE: &str =
    "page has top-level `<template slot=\"...\">` but no layout is selected";

/// Request-scoped values available to template functions during rendering.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderContext<'a> {
    csrf_token: Option<&'a str>,
}

impl<'a> RenderContext<'a> {
    /// Build a context carrying the current request's CSRF token, if any.
    pub fn with_csrf_token(csrf_token: Option<&'a str>) -> Self {
        Self { csrf_token }
    }
}

/// Rendered page nodes together with the component script URLs they need.
pub(crate) struct RenderedPage {
    /// Rendered page nodes.
    pub nodes: Vec<mrk::Node>,

    /// Manifest-resolved component script URLs used by the page and layout.
    pub component_script_urls: Vec<String>,
}

/// Render a page through its layout with the manifest-aware functions.
pub fn render_page(
    view: &View,
    name: &str,
    props: &Props,
    layout: Option<Option<&str>>,
    context: &RenderContext,
) -> Result<Vec<mrk::Node>, ViewError> {
    render_page_with_components(view, name, props, layout, context).map(|page| page.nodes)
}

/// Render a page and resolve the component scripts used by it and its layout.
pub(crate) fn render_page_with_components(
    view: &View,
    name: &str,
    props: &Props,
    layout: Option<Option<&str>>,
    context: &RenderContext,
) -> Result<RenderedPage, ViewError> {
    let engine = view.engine();
    let page_relative = PathBuf::from(format!("pages/{name}.html"));
    let page_path = view.root().join(&page_relative);

    if !page_path.is_file() {
        return Err(ViewEngineError::NotFound {
            kind: "page",
            name: name.to_string(),
        }
        .into());
    }

    let source = std::fs::read_to_string(&page_path).map_err(|err| {
        ViewEngineError::Diagnostics(vec![Diagnostic::new(
            &page_relative,
            1,
            1,
            format!("cannot read page: {err}"),
        )])
    })?;

    let tsx = view.tsx_manifest();
    let aliases = aliases_with_tsx(view, &tsx);
    let page_analysis = Template::parse_page_with_aliases(&source, &page_path, &aliases)
        .map_err(ViewEngineError::from)?;
    let page_props = page_props(engine, &page_relative, props)?;
    let layout_name = resolve_layout(engine, layout);

    if layout_name.is_none() && !page_analysis.named_slots.is_empty() {
        return Err(diagnostic_error(&page_relative, ORPHAN_NAMED_SLOT_MESSAGE));
    }

    if layout_name.is_some() && is_full_document(&page_analysis.template) {
        return Err(diagnostic_error(
            &page_relative,
            "full-document pages cannot use a layout",
        ));
    }

    let layout_template = match &layout_name {
        Some(name) => Some(load_layout(view, &page_relative, name, &aliases)?),
        None => None,
    };
    let functions = functions_for(view, context);
    let ctx = Context {
        functions: &functions,
        // Peninsular renders runtime pages without insular's generated
        // per-page motion stylesheet, so it keeps inline initial declarations.
        motion_styles: MotionStyleMode::Inline,
    };

    let nodes = match &layout_template {
        Some(layout) => render_with_layout(layout, &page_analysis, &page_props, &ctx),
        None => page_analysis
            .template
            .nodes_with_context(&page_props, &Slots::default(), &ctx),
    };
    let component_script_urls = super::component_assets::component_script_urls(
        view,
        &page_analysis.template,
        layout_template.as_ref(),
    );

    Ok(RenderedPage {
        nodes,
        component_script_urls,
    })
}

/// Render a component by tag name with the manifest-aware functions.
pub fn render_component(
    view: &View,
    tag: &str,
    props: &Props,
    context: &RenderContext,
) -> Result<Vec<mrk::Node>, ViewError> {
    let engine = view.engine();
    let tsx = view.tsx_manifest();
    let aliases = aliases_with_tsx(view, &tsx);
    let mut render_props = props.clone();
    let template = if let Some(entry) = engine.components().get(tag) {
        match aliases.precompiled(&entry.html_path) {
            Some(source) => Template::parse_with_aliases(source, &entry.html_path, &aliases)
                .map_err(ViewEngineError::from)?,
            None => Template::parse_file_with_aliases(&entry.html_path, &aliases)
                .map_err(ViewEngineError::from)?,
        }
    } else if let Some(component) = tsx.get(tag) {
        if let Some(state) = &component.initial_state {
            render_props
                .entry("state".to_string())
                .or_insert_with(|| state.clone());
        }
        Template::parse_with_aliases(&component.template, &component.source_path, &aliases)
            .map_err(ViewEngineError::from)?
    } else {
        return Err(ViewEngineError::NotFound {
            kind: "component",
            name: tag.to_string(),
        }
        .into());
    };
    let functions = functions_for(view, context);
    let ctx = Context {
        functions: &functions,
        // Peninsular renders runtime pages without insular's generated
        // per-page motion stylesheet, so it keeps inline initial declarations.
        motion_styles: MotionStyleMode::Inline,
    };

    Ok(template.nodes_with_context(&render_props, &Slots::default(), &ctx))
}

fn functions_for(view: &View, context: &RenderContext) -> ViewFunctions {
    ViewFunctions::with_csrf_token(
        view.manifest().clone(),
        context.csrf_token.map(str::to_string),
    )
}

fn load_layout(
    view: &View,
    page_relative: &Path,
    name: &str,
    aliases: &Aliases,
) -> Result<Template, ViewError> {
    let layout_path = view.root().join("layouts").join(format!("{name}.html"));

    match Template::parse_file_with_aliases(&layout_path, aliases) {
        Ok(layout) => Ok(layout),
        Err(err) => {
            let mut diagnostics = vec![Diagnostic::new(
                page_relative,
                1,
                1,
                format!("missing layout `{name}` at `{}`", layout_path.display()),
            )];
            diagnostics.extend(err.diagnostics);
            Err(ViewEngineError::Diagnostics(diagnostics).into())
        }
    }
}

/// Overlay the precompiled TSX component templates on the site aliases.
fn aliases_with_tsx(view: &View, tsx: &TsxManifest) -> Aliases {
    let mut aliases = view.engine().config().aliases.clone();
    for component in tsx.iter() {
        aliases =
            aliases.with_precompiled(component.source_path.clone(), component.template.clone());
        if let Some(state) = &component.initial_state {
            aliases = aliases.with_precompiled_state(component.source_path.clone(), state.clone());
        }
    }
    aliases
}

fn render_with_layout(
    layout: &Template,
    page_analysis: &PageAnalysis,
    page_props: &Props,
    ctx: &Context,
) -> Vec<mrk::Node> {
    let body = page_analysis
        .template
        .nodes_with_context(page_props, &Slots::default(), ctx);
    let mut named = BTreeMap::new();

    for slot in page_analysis.named_slots.keys() {
        named.insert(
            slot.clone(),
            page_analysis.named_slot_nodes_with_context(slot, page_props, ctx),
        );
    }

    let slots = Slots {
        default: body,
        named,
    };

    layout.nodes_with_context(page_props, &slots, ctx)
}

fn resolve_layout(engine: &ViewEngine, layout: Option<Option<&str>>) -> Option<String> {
    match layout {
        Some(Some(name)) => Some(name.to_string()),
        Some(None) => None,
        None => engine.config().layout.clone(),
    }
}

fn is_full_document(template: &Template) -> bool {
    for root in template.nodes(&Props::new(), &Slots::default()) {
        match root {
            mrk::Node::Raw(text) if text.to_ascii_lowercase().starts_with("<!doctype") => {
                return true;
            }
            mrk::Node::Element(el) if el.name == "html" => return true,
            _ => {}
        }
    }

    false
}

#[cfg(test)]
mod tests;
