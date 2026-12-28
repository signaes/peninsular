# Controllers

A controller exposes RESTful actions for a resource. It is a `Clone + Send + Sync
+ 'static` type that implements the `Controller` trait.

## Basic controller

```rust
use axum::response::{Html, IntoResponse, Response};
use peninsular::{Controller, ControllerContext, Error, Query, Repository};
use crate::models::post::Post;

#[derive(Clone)]
pub struct PostsController;

impl Controller for PostsController {
    fn base_path() -> &'static str {
        "/posts"
    }

    async fn index(ctx: ControllerContext) -> Result<Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let posts = repo.find_all(Query::all()).await?;

        let html = ctx.view().render_page(
            "posts/index",
            serde_json::json!({ "posts": posts.items }),
        )?;

        Ok(Html(html).into_response())
    }

    async fn show(ctx: ControllerContext, id: i64) -> Result<Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let post = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;

        let html = ctx.view().render_page(
            "posts/show",
            serde_json::json!({ "post": post }),
        )?;

        Ok(Html(html).into_response())
    }
}
```

## ControllerContext

`ControllerContext` is the per-request object passed to every action. It
provides:

- `config()` — reference to the loaded `Config`.
- `view()` — request-bound view renderer (dereferences to `View`) that supplies
  request-scoped template helpers such as `csrf_token()`.
- `session()` — reference to the current `Session`.
- `repository::<T>()` — a `SqlxRepository<'_, T>` for the given model.
- `transaction(...)` — run a multi-model transaction with automatic rollback on
  error.

It intentionally does **not** expose the raw `Database` handle. Controllers talk
to persistence through repositories.

## RESTful routes

Mounting a controller generates these routes:

| Route | Action | Purpose |
|---|---|---|
| `GET /posts` | `index` | list all |
| `GET /posts/new` | `new` | show create form |
| `POST /posts` | `create` | create a record |
| `GET /posts/:id` | `show` | show one record |
| `GET /posts/:id/edit` | `edit` | show edit form |
| `PUT /posts/:id` | `update` | update a record |
| `DELETE /posts/:id` | `destroy` | delete a record |

Unimplemented actions default to `Error::NotFound`.

## Plain Axum routes

Peninsular never boxes you in. Use `Application::route` for plain Axum handlers:

```rust
use axum::{routing::get, response::Html};

let app = Application::new(config).await?
    .resource::<PostsController>()
    .route("/health", get(health_check));
```

## Sessions and flash

`ControllerContext::session()` returns the signed cookie session for the current
request:

```rust
ctx.session().set("user_id", user_id.to_string());
ctx.session().flash("Post created successfully.");
```

Flash messages are read and cleared with `take_flash`:

```rust
if let Some(message) = ctx.session().take_flash() {
    // render message in the view
}
```

## CSRF protection

Views render the hidden CSRF field with the `csrf_token()` template helper,
`ctx.csrf_token()` exposes the raw token in Rust, and the `CsrfForm<T>`
extractor validates submitted forms. See [`docs/csrf.md`](./csrf.md) for
details.

## HTML form method override

HTML forms can only use `GET` and `POST`. Peninsular applies a `_method` form
field middleware automatically, so a form like this is routed as `PUT`:

```html
<form method="post" action="/posts/1">
  <input type="hidden" name="_method" value="put" />
  <input type="hidden" name="csrf_token" value="{{ csrf_token() }}" :if="csrf_token()" />
  <!-- fields -->
</form>
```

The middleware rewrites the request method before routing when it sees
`application/x-www-form-urlencoded` body containing `_method=put`,
`_method=patch`, or `_method=delete`.
