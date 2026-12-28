# Views

Peninsular uses the [`insular`](https://github.com/signaes/insular) HTML
component library for views. `View` is a thin wrapper around
`insular::ViewEngine` that converts any `Serialize` type into `insular::Value`.

Controllers return `Page` or `Fragment` values that carry the `mrk::Node` AST
until the framework converts them into an HTTP response. This lets Peninsular
apply layouts, run middleware, and handle HTMX partials without changing handler
code.

## Directory layout

Views are loaded from `app/views/` by default (configurable in
`Peninsular.toml`):

```
app/views/
├── pages/
│   ├── index.html
│   └── posts/
│       ├── index.html
│       └── show.html
├── components/
│   └── greeting.html
└── layouts/
    └── application.html
```

## Rendering a page

```rust
use axum::response::{IntoResponse, Response};

async fn index(ctx: ControllerContext) -> Result<Response, Error> {
    let page = ctx.view().render_page(
        "index",
        serde_json::json!({
            "title": "Welcome",
            "posts": posts,
        }),
    )?;

    Ok(page.into_response())
}
```

`render_page("index", props)` returns a `Page` that renders
`app/views/pages/index.html` through the default layout (`application` unless
configured otherwise).

## Rendering a component

```rust
let fragment = ctx.view().render_component(
    "greeting",
    serde_json::json!({ "name": "Peninsular" }),
)?;
```

`render_component("tag", props)` returns a `Fragment` that skips the site
layout.

## HTMX / salt-bridge partials

Use `PageOrFragment` when a route should render a full page for normal requests
and only a component for HTMX or salt-bridge requests:

```rust
use axum::http::HeaderMap;
use peninsular::view::{Fragment, Page, PageOrFragment};

fn wants_fragment(headers: &HeaderMap) -> bool {
    headers.get("HX-Request").is_some()
        || headers.get("X-Insular-Bridge").is_some()
}

async fn user_card(
    ctx: ControllerContext,
    headers: HeaderMap,
) -> Result<PageOrFragment, Error> {
    let props = user_props().await?;

    if wants_fragment(&headers) {
        Ok(ctx.view().render_component("user-card", props)?.into())
    } else {
        Ok(ctx.view().render_page("users/show", props)?.into())
    }
}
```

## Page and Fragment helpers

- `Page::from_template(view, "page-name", props)` — render a page through the
  default layout.
- `Page::with_title(title)` — set the title passed to the layout.
- `Page::with_status(status)` — set the HTTP status.
- `Fragment::from_component(view, "tag", props)` — render a registered
  component.
- `Fragment::from_template(view, "page-name", props)` — render a page without a
  layout.

## Layout wrapping

For v0.1 the layout is an insular template with a `<slot>` for the page body.
Peninsular renders the page AST first, then passes the resulting HTML as a
`body` prop to the layout template. Because `Page` carries the AST, a future
optimization can inject the AST directly into the layout without stringifying
intermediate HTML.

## Middleware on the AST

Because `Page` and `Fragment` carry `Vec<mrk::Node>`, middleware can transform
the tree before the response is produced. This is useful for injecting CSRF meta
tags, nonce attributes, or request tracing IDs.

## Props conversion

`View::render_page` and `View::render_component` accept any `Serialize` value.
They convert JSON values into `insular::Value`:

- `serde_json::Value::Null` → `Value::Null`
- `Bool` → `Value::Bool`
- `Number` → `Value::Int` or `Value::Float`
- `String` → `Value::String`
- `Array` → `Value::List`
- `Object` → `Value::Map`

Model structs should derive `Serialize` so they can be passed directly as props.

## Embedding views in release builds

`embed_views!("app/views")` loads views from disk in development and embeds
them in the binary for release builds. The macro embeds every non-hidden file
whose bytes are valid UTF-8 (for example `.html` templates, `insular.json`, and
other text sources), in sorted path order. Files with non-UTF-8 bytes — such as
fonts (`.ttf`, `.woff2`) and images (`.png`, `.jpg`) under
`app/views/static/` — are skipped so they never break `include_str!`.

Binary assets are not embedded. Build them into `dist` (for example with
`insular build`) and serve them from `dist` instead of placing them in the
embedded view sources.

## Learn more

See the [`insular` documentation](https://github.com/signaes/insular) for the
full template language: imports, props, slots, directives (`:if`, `:each`,
`:html`), islands, salt, and design-system tokens.
