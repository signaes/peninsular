# CSRF protection

Peninsular uses the synchronizer-token pattern by default: a token is stored in
the signed session and rendered into forms. The token is rotated on login to
prevent fixation attacks.

## Rendering the token

Views render the hidden field themselves with the `csrf_token()` template
helper. `ControllerContext::view()` binds the current request session to the
view renderer, so the handler passes no `csrf_token` prop:

```rust
async fn new(ctx: ControllerContext) -> Result<Response, Error> {
    let page = ctx.view().render_page("posts/new", serde_json::json!({}))?;
    Ok(page.into_response())
}
```

In a view, write the hidden field with the helper:

```html
<form method="post" action="/posts">
  <input type="hidden" name="csrf_token" value="{{ csrf_token() }}" :if="csrf_token()">
  <!-- fields -->
</form>
```

`csrf_token()` returns the token for the current request session, generating
one on first use, and returns `null` when rendering outside a request context
(for example a test without a session). With `:if="csrf_token()"` the input is
omitted entirely in that case, and nothing panics.

The helper returns only the token, not the whole `<input>` element. Insular
escapes `{{ … }}` output, including attribute values, and its `:html`
directive replaces an element's children rather than emitting a bare fragment,
so a whole-element helper would either be escaped or need a wrapper. Writing
the input with normal attribute interpolation lets the renderer escape the
token for attribute context.

`ControllerContext::csrf_token()` remains available in Rust handlers when you
need the raw token, for example for a `<meta>` tag or manual validation.

## Validating the token

### Automatic validation with `CsrfForm`

For HTML forms, use `CsrfForm<T>` instead of Axum's `Form<T>`. It deserializes
the form, expects a `csrf_token` field, and returns `403 Forbidden` if the token
is missing or invalid.

```rust
use peninsular::{CsrfForm, Error, HasCsrfToken};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PostForm {
    csrf_token: String,
    title: String,
    body: String,
}

impl HasCsrfToken for PostForm {
    fn csrf_token(&self) -> &str { &self.csrf_token }
}

async fn create(
    CsrfForm(form): CsrfForm<PostForm>,
) -> Result<Response, Error> {
    // form has been verified; use form.title, form.body ...
}
```

### Manual validation

For non-form requests (JSON, HTMX), validate a header or body token directly:

```rust
use axum::http::Method;
use peninsular::csrf::Csrf;

async fn create(ctx: ControllerContext) -> Result<Response, Error> {
    let supplied = "token-from-form-or-header";
    ctx.verify_csrf(supplied, &Method::POST)?;
    // ...
}
```

`verify` rejects tokens on safe methods (`GET`, `HEAD`, `OPTIONS`, `TRACE`).
State-changing actions must use `POST`, `PUT`, `PATCH`, or `DELETE`.

## Double-submit cookie

For API or HTMX-heavy apps, enable the double-submit cookie pattern:

```rust
let csrf = Csrf::with_config(CsrfConfig {
    double_submit_cookie: true,
    same_site: SameSite::Strict,
    ..Default::default()
});
```

The server sets a non-`HttpOnly` cookie named `csrf_token`. JavaScript reads the
cookie and sends it back as the `X-CSRF-Token` header or a `csrf_token` form
field. Validation then compares the cookie value with the submitted value:

```rust
let cookie_value = "value-from-cookie";
let header_value = "value-from-header";

if !csrf.verify_double_submit(Some(cookie_value), Some(header_value), &Method::POST) {
    return Err(Error::Forbidden);
}
```

Use `csrf.cookie_attributes(secure)` to build the cookie attributes string.
