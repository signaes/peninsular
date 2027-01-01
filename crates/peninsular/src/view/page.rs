//! Typed view responses that carry the `mrk::Node` AST until response time.

use axum::http::StatusCode;
use serde::Serialize;

use super::render::RenderContext;
use super::{View, ViewError};

/// A full-page response carrying an `mrk::Node` AST.
///
/// `Page` is converted to an HTTP response by the framework, which applies the
/// site layout and any AST middleware before stringifying the tree. Controllers
/// can return `Result<Page, Error>` and call `.into_response()` on it, or rely
/// on the Axum `IntoResponse` implementation when used as a plain handler
/// return type.
#[derive(Debug, Clone)]
pub struct Page {
    /// Rendered page nodes.
    pub nodes: Vec<mrk::Node>,

    /// Optional page title passed to the layout.
    pub title: Option<String>,

    /// HTTP status code.
    pub status: StatusCode,
}

/// A partial response carrying an `mrk::Node` AST.
///
/// Fragments skip the site layout and are useful for HTMX/salt-bridge requests
/// that only need a component or page region.
#[derive(Debug, Clone)]
pub struct Fragment {
    /// Rendered fragment nodes.
    pub nodes: Vec<mrk::Node>,

    /// HTTP status code.
    pub status: StatusCode,
}

impl Page {
    /// Render a page template through the default layout.
    pub fn from_template(
        view: &View,
        name: &str,
        props: impl Serialize,
    ) -> Result<Self, ViewError> {
        Self::from_template_with_context(view, name, props, &RenderContext::default())
    }

    /// Render a page template with request-scoped template context.
    pub(crate) fn from_template_with_context(
        view: &View,
        name: &str,
        props: impl Serialize,
        context: &RenderContext,
    ) -> Result<Self, ViewError> {
        let props = super::serialize_props(props)?;
        let rendered =
            super::render::render_page_with_components(view, name, &props, None, context)?;
        let manifest = view.manifest();
        let nodes = super::tokens::inject_tokens_link(rendered.nodes, manifest.tokens_url());
        let nodes = super::component_assets::inject_component_scripts(
            nodes,
            &rendered.component_script_urls,
        );
        let nodes = super::islands::inject_island_assets(view, nodes);
        let nodes = super::motion::inject_motion(view, nodes)?;
        let nodes = super::salt::inject_salt_script(view, nodes)?;
        let nodes = super::reload::inject_reload_script(nodes, view.live_reload_enabled());

        Ok(Self {
            nodes,
            title: None,
            status: StatusCode::OK,
        })
    }

    /// Set the page title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Set the HTTP status code.
    pub fn with_status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }
}

impl Fragment {
    /// Render a registered component by tag name.
    pub fn from_component(
        view: &View,
        tag: &str,
        props: impl Serialize,
    ) -> Result<Self, ViewError> {
        Self::from_component_with_context(view, tag, props, &RenderContext::default())
    }

    /// Render a registered component with request-scoped template context.
    pub(crate) fn from_component_with_context(
        view: &View,
        tag: &str,
        props: impl Serialize,
        context: &RenderContext,
    ) -> Result<Self, ViewError> {
        let props = super::serialize_props(props)?;
        let nodes = super::render::render_component(view, tag, &props, context)?;

        Ok(Self {
            nodes,
            status: StatusCode::OK,
        })
    }

    /// Render a page template without a layout.
    pub fn from_template(
        view: &View,
        name: &str,
        props: impl Serialize,
    ) -> Result<Self, ViewError> {
        let props = super::serialize_props(props)?;
        let nodes =
            super::render::render_page(view, name, &props, Some(None), &RenderContext::default())?;

        Ok(Self {
            nodes,
            status: StatusCode::OK,
        })
    }

    /// Set the HTTP status code.
    pub fn with_status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }
}

/// A response that is either a full page or a fragment.
///
/// Useful for handlers that want to serve the same route as both a full page
/// and an HTMX partial.
#[derive(Debug, Clone)]
pub enum PageOrFragment {
    /// Full page response.
    Page(Page),

    /// Partial fragment response.
    Fragment(Fragment),
}

impl From<Page> for PageOrFragment {
    fn from(page: Page) -> Self {
        Self::Page(page)
    }
}

impl From<Fragment> for PageOrFragment {
    fn from(fragment: Fragment) -> Self {
        Self::Fragment(fragment)
    }
}

/// Render nodes to an HTML string using insular's renderer.
pub fn render_nodes(nodes: &[mrk::Node]) -> String {
    insular::render_nodes(nodes)
}
