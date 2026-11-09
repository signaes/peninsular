# Views

Peninsular uses the [`insular`](https://github.com/signaes/insular) HTML
component library for views. `View` is a thin wrapper around
`insular::ViewEngine` that converts any `Serialize` type into `insular::Value`.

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
async fn index(ctx: ControllerContext) -> Result<Response, Error> {
    let html = ctx.view().render_page(
        "index",
        serde_json::json!({
            "title": "Welcome",
            "posts": posts,
        }),
    )?;

    Ok(Html(html).into_response())
}
```

`render_page("index", props)` renders `app/views/pages/index.html` through the
default layout (`application` unless configured otherwise).

## Rendering a component

```rust
let html = ctx.view().render_component("greeting", serde_json::json!({ "name": "Peninsular" }))?;
```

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

## Learn more

See the [`insular` documentation](https://github.com/signaes/insular) for the
full template language: imports, props, slots, directives (`:if`, `:each`,
`:html`), islands, salt, and design-system tokens.
