# CSRF protection

Peninsular uses the synchronizer-token pattern by default: a token is stored in
the signed session and rendered into forms. The token is rotated on login to
prevent fixation attacks.

## Rendering the token

```rust
async fn new(ctx: ControllerContext) -> Result<Response, Error> {
    let token = peninsular::csrf::token(ctx.session());
    // render form with token ...
}
```

In a view, include the token as a hidden field:

```html
<form method="post" action="/posts">
  <input type="hidden" name="csrf_token" value="{{ csrf_token }}" />
  <!-- fields -->
</form>
```

## Validating the token

```rust
use axum::http::Method;
use peninsular::csrf::Csrf;

async fn create(ctx: ControllerContext) -> Result<Response, Error> {
    let csrf = Csrf::new();
    let supplied = "token-from-form-or-header";

    if !csrf.verify(ctx.session(), supplied, &Method::POST) {
        return Err(Error::Forbidden);
    }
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
