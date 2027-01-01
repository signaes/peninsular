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

## Static assets and the built manifest

`insular build` (run from the views root, e.g. `cd app/views && insular build`)
writes built assets under `app/views/dist/`:

```
app/views/dist/
├── assets.json
├── insular-tokens.css
└── static/
    ├── style.<hash>.css
    └── fonts/
        └── Inter.<hash>.ttf
```

`dist/assets.json` is a JSON object mapping each logical asset URL to its built
URL:

```json
{
  "/static/style.css": "/static/style.a0182bec372289b2.css",
  "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80ff49ddca.ttf",
  "/insular-tokens.css": "/insular-tokens.css"
}
```

`View::load` reads `<views root>/dist/assets.json` when it exists. Runtime
rendering resolves `{{ static('style.css') }}` and
`{{ static('fonts/Inter.ttf') }}` through the manifest, so templates can use
logical names and get the hashed URLs in both debug and release:

```html
<link rel="stylesheet" href="{{ static('style.css') }}">
<style>
  @font-face {
    font-family: 'Inter';
    src: url({{ static('fonts/Inter.ttf') }}) format('truetype');
  }
</style>
```

When the manifest is absent, or the manifest has no entry for a logical name,
`static(...)` keeps the logical path (`/static/style.css`), never an empty
string. A malformed manifest is a load error rather than a panic. The same
manifest-backed `static(...)` is available in components rendered through
`render_component`.

Production loads the manifest once at startup and keeps that copy for the life
of the process. In development, runtime views refresh the manifest on request
when `dist/assets.json` (or `dist/insular-tokens.css`) has a different
modification time or size from the loaded copy, so pages rendered after a
rebuild link the fresh hashed URLs and the asset fallback resolves them without
restarting the application. When a refresh finds the manifest missing or
unparsable, the runtime keeps the last good manifest and logs a warning instead
of failing the request.

### Serving built assets

`Application` mounts the built assets from `<views root>/dist` as the router's
fallback, so the framework serves them without any application route and
`TestApp` gets the same mount for integration tests:

- `/static/<path>` is served from `<views root>/dist/static/<path>`, so a
  hashed URL such as `/static/style.a0182bec372289b2.css` resolves directly.
- A logical name from `dist/assets.json` resolves to its built file: a request
  for `/static/style.css` serves the hashed CSS, and
  `/static/fonts/Inter.ttf` serves the hashed font.
- `/insular-tokens.css` is served from `<views root>/dist/insular-tokens.css`
  (or from the built tokens URL the manifest lists, which also resolves
  directly).
- `/salt-<hash>.js` is served from `<views root>/dist/salt-<hash>.js` as
  `text/javascript`. Salt bundles are generated at render time and are not
  listed in `dist/assets.json`.
- `/motion-<hash>.js` is served from `<views root>/dist/motion-<hash>.js` as
  `text/javascript`. Motion bundles are generated at render time and are not
  listed in `dist/assets.json`.
- `/components/<name>` is served from `<views root>/dist/components/<name>`.
  A component asset's logical URL (`/components/<stem>.js` or
  `/components/<stem>.css`) resolves through `dist/assets.json` to its hashed
  built file, and a hashed URL resolves directly. A missing file or an unsafe
  path escaping `dist/components` answers 404.

In development the fallback uses the refreshed manifest on each request; in
production it uses the manifest loaded at startup.

When the manifest is absent or has no entry for a logical name, the request
falls back to `<views root>/dist/static/<name>`, so a non-hashed file still
resolves. A missing `dist` directory, missing manifest, or missing file answers
404 per request; the application still starts and serves its own routes. A
malformed `assets.json` is still a load error.

The mount is a fallback, not a route: any route the application mounts itself
takes precedence, including a route under `/static/` or
`/insular-tokens.css`. Built assets are served with content types from their
extension (`text/css`, `font/ttf`, `image/svg+xml`, and common web asset types;
unknown extensions use `application/octet-stream`).

## Component scripts and styles

A component can ship a sibling `.ts` or `.js` script and a `.css` stylesheet.
`insular build` compiles a `.ts` sibling (preferring it over `.js`) or copies a
`.js` sibling to `dist/components/<stem>.<hash>.js`, and writes component CSS to
`dist/components/<stem>.<hash>.css`. The manifest records the logical URLs
`/components/<stem>.js` and `/components/<stem>.css` next to the hashed URLs:

```json
{
  "/components/counter.js": "/components/counter.a1b2c3d4.js",
  "/components/counter.css": "/components/counter.55667788.css"
}
```

For a full page rendered at runtime, Peninsular discovers the regular
components used by the parsed page template and its layout through insular's
public component asset planning API (`insular::component_assets`, including
nested components and slot content, and excluding island components). Every
component with a `.ts` or `.js` sibling contributes a
`<script type="module" src="<hashed component script>"></script>` tag resolved
through the manifest and appended before `</body>`:

```html
<script type="module" src="/components/counter.a1b2c3d4.js"></script>
```

Components without a script sibling add nothing. When the manifest is absent or
has no entry for a component, the logical `/components/<stem>.js` URL is kept
and rendering does not panic. Component scripts coexist with the salt runtime
bundle and the development reload script before `</body>`. Fragments rendered
with `render_component`, `Fragment::from_template`, or the fragment branch of
`PageOrFragment` never carry component script tags.

## Design tokens stylesheet

When `insular build` generates design tokens (from `insular.json` `css.tokens`
or `DESIGN.md`), it writes `dist/insular-tokens.css`. Runtime full pages inject
`<link rel="stylesheet" href="/insular-tokens.css">` as the first child of
`<head>` when the manifest lists `/insular-tokens.css` or when
`dist/insular-tokens.css` exists next to the manifest. If the page already
links that stylesheet, the link is not duplicated. Fragments rendered with
`render_component` or `Fragment::from_template` do not inject the link.

## Salt runtime bundle

Full pages rendered at runtime ship the tree-shaken salt client bundle that
powers `@click`/`@keydown` bindings and `:bridge` / `:bridge-stream`
attributes. After rendering a page, Peninsular reads the salt usage from the
page's actual rendered nodes through insular's public render-metadata API
(`insular::view_engine::metadata_from_nodes`), generates the bundle through
insular's salt bundle API, names it deterministically as `salt-<hash>.js`, and
writes it under `<views root>/dist/`:

```html
<script type="module" src="/salt-<hash>.js"></script>
```

The script tag is appended before `</body>`. Pages whose rendered nodes have no
salt usage get no script tag and write no bundle. Because usage comes from the
rendered nodes, a conditional binding such as `:if="enabled"` only contributes
to the bundle when it actually renders, so the runtime bundle can differ from
any bundle a static `insular build` wrote for the same template.

A page with bridge links or forms (`:bridge`) gets a bundle that includes the
bridge-links runtime, so clicks and submissions send the
`X-Insular-Bridge: 1` request and swap the target; a page with
`:bridge-stream` gets the stream runtime. The development live-reload script
and the salt script coexist on the same page.

Fragments rendered with `render_component`, `Fragment::from_template`, or the
fragment branch of `PageOrFragment` never get the salt script tag and never
write a bundle. The asset fallback serves `/salt-<hash>.js` from
`<views root>/dist/` as `text/javascript`; an unknown bundle name answers 404,
and a missing `dist` directory does not panic (a full page with salt usage
creates `dist` when it writes the bundle).

## Motion runtime

Full pages rendered at runtime honor insular's `motion.styles` setting in
`insular.json`: the default is `"stylesheet"`, and `{"motion": {"styles":
"inline"}}` opts into inline declarations (the documented CSS-05 exception).

In stylesheet mode, rendered motion elements carry
`data-insular-motion-style="<id>"` attributes and no motion `style=`
attribute. Because a per-request host cannot precompute a static per-page
stylesheet asset, Peninsular collects the motion declarations from the
rendered page nodes and injects a per-response
`<style data-insular-motion-rules>[data-insular-motion-style="<id>"]{…}</style>`
block as the first child of `<head>`, before the design-tokens link and the
layout's author stylesheets, so author CSS overrides initial motion values by
source order. A page without motion elements gets no rules block; inline mode
keeps inline declarations and emits no rules block.

A page whose rendered nodes use motion also receives the reduced-motion and
no-JavaScript safety styles (`<style data-insular-motion-styles>` plus
`<noscript><style>`) and the tree-shaken motion client bundle, named
deterministically as `motion-<hash>.js`, written under `<views root>/dist/`,
and linked before `</body>`:

```html
<script type="module" src="/motion-<hash>.js"></script>
```

Pages without motion write no bundle and get none of the motion rules,
safety styles or script tags. Component fragments (`render_component`,
`Fragment::from_template`) render with the configured motion style mode but do
not inject rules, safety styles or the bundle; like insular's `ViewEngine`,
they rely on the motion runtime applying initial declarations inline on mount
so bridge or SSR swaps without a matching page rule start correctly. The asset
fallback serves `/motion-<hash>.js` from `<views root>/dist/` as
`text/javascript`; an unknown bundle name answers 404.

## Development live reload

When the application runs in the development environment
(`[application] env = "development"`, the default), full pages rendered by the
runtime views include a small reload script as the last child of `<body>`,
marked with `data-peninsular-reload`:

```html
<script data-peninsular-reload>new EventSource('/__peninsular/dev/events').onmessage=function(){location.reload()};</script>
```

The script opens `GET /__peninsular/dev/events`, a `text/event-stream`
response on the app router. The endpoint polls the build outputs —
`dist/assets.json`, `dist/insular-tokens.css`, and the `dist/.reload` stamp —
comparing each file's modification time and size every 250 ms inside the
connection task. When any of them changes, the stream sends a `data: reload`
event and the page reloads; `EventSource` reconnects on its own after the
reload. The connection task records the fingerprint when the connection opens,
so connecting to an existing build does not trigger an immediate reload. When
`dist` is absent the stream stays open with keep-alive comments every 15
seconds and emits an event once the build appears.

`peninsular dev` runs insular's build/watch loop in-process through the
`insular::dev` library API (no child `insular` process). After every build
outcome, success or failure, it increments `dist/.reload`, which is the reload
signal for template-only rebuilds that leave `assets.json` and the tokens
unchanged. `peninsular serve` is the production entry and never builds views,
watches, or serves the reload endpoint. Fragments and partials rendered with
`render_component` or `Fragment::from_template` never include the script.
Outside development (production or test environments) pages omit the script
and the `/__peninsular/dev/events` route is not mounted, so it answers 404
through the asset fallback. In tests, `TestApp::new_in_with_env(root, env)`
selects the environment explicitly.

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
