# Peninsular Architecture

Status: M0 design locked on 2026-11-09; M1 implemented on 2026-11-09; M2 background jobs implemented on 2026-11-09 with a dedicated SQLite database for the queue. 2026-12-29: 0.1.0-alpha.1 pre-alpha publish; Postgres support was removed from the runtime on 2026-12-28 (commit 914455b) because only the SQLite path was tested and maintained, and the CLI/docs now scaffold SQLite only. 2026-12-30: 0.1.0-alpha.4 release — temporary local insular path pin removed; peninsular resolves insular `0.6.0-alpha.5` from crates.io. 2026-12-30: 0.1.0-alpha.5 release — runtime views load precompiled TSX component templates and manifest initial state, mount TSX islands with declarative state and serve island assets; resolves insular `0.6.0-alpha.6` from crates.io. 2026-12-30: 0.1.0-alpha.6 release — dependency refresh to insular `0.6.0-alpha.7` (TSX fragment, child component import and template-literal lowering). 2026-12-30: 0.1.0-alpha.7 release — dependency refresh to insular `0.6.0-alpha.8` (TSX island invocation lowering, component-root island hydration, keydown transitions and salt bundle filtering). 2026-12-30: 0.1.0-alpha.8 release — dependency refresh to insular `0.6.0-alpha.10` (TSX authoring types, component distribution and versioned TSX rendering). 2026-12-30: 0.1.0-alpha.9 release — dependency refresh to insular `0.6.0-alpha.11` (Salt ignores compact TSX island bindings inside island roots). 2027-01-01: 0.1.0-alpha.10 release — dependency refresh to insular `0.6.0-alpha.15` and mrk-css `0.3.1`; carries newtype primary keys and the app skills shipped in the CLI. 2027-01-01: runtime views follow insular's `motion.styles` setting (default `stylesheet`: per-response `<style data-insular-motion-rules>`, reduced-motion/no-JS safety styles, and tree-shaken `motion-<hash>.js` bundles served from `dist`; `inline` opt-in keeps inline declarations) (card main-0076). 2027-01-01: 0.1.0-alpha.11 release — runtime views render in insular's motion stylesheet mode with inline opt-in (card main-0076); config environment overrides load through an injected EnvSource for deterministic tests and the unused temp-env test dependency is removed (card main-0077).

Peninsular is a Rails/Django-inspired web framework for Rust. It sits on top of Axum, SQLx, SQLite, and the `insular` HTML component library.

## Goals

- Let a solo developer spin up a server-rendered web app in minutes.
- Favor convention over configuration (directory layout, naming, defaults).
- Keep SQLite as the only runtime database; Postgres stays a future option behind the `Repository<T>` trait.
- Expose Axum escape hatches everywhere so the framework never boxes you in.

## Non-goals

- Competing with generic full-stack frameworks (Django, Rails, Laravel).
- Admin interface, background jobs, or mailers in M0.
- Frontend SPA support beyond what `insular` islands already provide.

## Locked decisions

| # | Decision | Notes |
|---|---|---|
| 1 | Workspace with three crates in M0 | `peninsular` (lib), `peninsular-macros` (proc macros), `peninsular-cli` (binary). |
| 2 | SQLite primary, Postgres deferred | Diverged 2026-12-28 (commit 914455b): runtime is SQLite only, `db::Dialect` has only `Sqlite`, and SQLx is compiled without the `postgres` feature. Postgres remains a future `Repository<T>` implementation. |
| 3 | SQLite migrations | Diverged 2026-12-28: migrations live under `migrations/sqlite/` and apply in version order; dialect selection is removed. |
| 4 | Repository trait + `#[derive(CrudModel)]` | Explicit SQLx queries underneath; derive removes boilerplate. |
| 5 | View root at `app/views/` | Subdirectories: `pages/`, `components/`, `layouts/`. |
| 6 | Small CLI in M0 | `peninsular new`, `dev`, `serve`, `migrate`, `generate`. |
| 7 | Built-ins in M0 | Cookie sessions + flash, CSRF tokens, dev/prod error pages, auth scaffold (trait + route hook). |
| 8 | Views carry the `mrk::Node` AST until response time | `Page` and `Fragment` wrap `Vec<mrk::Node>` so peninsular can apply layouts, middleware, and HTMX partials before stringification. Axum `IntoResponse` lives behind a feature flag. |

## Workspace layout

```
peninsular/
├── Cargo.toml                 # workspace manifest
├── ARCHITECTURE.md            # this file
├── crates/
│   ├── peninsular/            # framework library
│   ├── peninsular-macros/     # #[derive(CrudModel)], #[controller], etc.
│   └── peninsular-cli/        # peninsular binary
├── examples/
│   └── hello/                 # demo app exercising M0 features
└── AGENTS.md                  # working agreement
```

An application built with Peninsular looks like:

```
my_app/
├── Cargo.toml
├── Peninsular.toml
├── migrations/
│   └── sqlite/
│       └── 001_initial.sql
├── app/
│   ├── controllers/
│   ├── models/
│   └── views/
│       ├── pages/
│       ├── components/
│       └── layouts/
├── src/
│   ├── main.rs
│   └── lib.rs
├── public/
└── tests/
```

## Crate responsibilities

### `crates/peninsular`

Public modules:

- `config` — load `Peninsular.toml`, environment overrides, `.env` support.
- `db` — SQLx pool construction, migration runner, dialect detection.
- `model` — `Model` trait, query helpers, newtype ID support.
- `repository` — `Repository<T>` trait and SQLx implementation.
- `controller` — `Controller` trait, resource routing, request/response helpers.
- `view` — `insular::ViewEngine` wrapper, render helpers, asset routes.
- `session` — cookie sessions and flash messages.
- `csrf` — token generation, validation, double-submit cookie support.
- `auth` — `Authenticate` trait and login/logout route scaffold.
- `email` — `EmailSender` trait with dev backends.
- `validation` — form/model validation helpers.
- `i18n` — locale catalogs and translation lookup.
- `jobs` — background job queue and worker pool.
- `error` — central `Error` type and `IntoResponse` error pages.
- `app` — `Application` builder that composes router, state, middleware.
- `testing` — `TestApp`, in-memory DB fixtures, request helpers.

### `crates/peninsular-macros`

- `#[derive(CrudModel)]` on structs with `#[table = "..."]` and `#[primary_key]`.
- `#[controller]` and `#[action]` for routing.

### `crates/peninsular-cli`

- `peninsular new <name>` — scaffold a new app.
- `peninsular dev` — load config, apply migrations, run the fail-fast initial view build and in-process watch loop through `insular::dev::watch`, start the app with `cargo run`, print the bind URL, print rebuild outcomes, and bump `dist/.reload` after every build outcome.
- `peninsular serve` — production entry: load config, apply migrations, run the app from a release build (`cargo run --release` or the built `target/release/<name>` binary), print the bind URL, and exit with the app's status; no view build, watcher, or reload.
- `peninsular migrate` — run pending migrations.
- `peninsular seed` — run the application-owned seed binary (`cargo run --bin seed`), which loads config, applies pending migrations, calls `seeds::run`, prints the report, and propagates its exit code.
- `peninsular generate <scaffold|controller|model|migration>` — code generators.

## Database strategy

- Use `sqlx::query!` / `query_as!` macros for compile-time checked SQL.
- `DATABASE_URL` must name a SQLite database:
  - `sqlite:./db/development.db` → SQLite with WAL, normal sync, 64MB cache.
- Migrations live under `migrations/sqlite/NNN_name.sql`. The migration runner applies pending files in version order inside a transaction.
- In development, `peninsular dev` runs migrations automatically unless `auto_migrate = false` in `Peninsular.toml`.
- IDs are newtypes: e.g. `#[derive(sqlx::Type)] #[sqlx(transparent)] struct UserId(i64);`. `SqlxModel` accepts any `Model::Id` that SQLx can bind and decode for SQLite, so models use typed IDs directly (2026-12-31, card main-0065).

## View strategy

- `ViewEngine::load(app_root.join("app/views"))` at startup.
- Runtime templates render through `insular_core` with peninsular's own
  `ExprFunctions` context (2026-12-28, card main-0037): `insular::ViewEngine`
  renders with `Context::default()` and no function registry, so peninsular
  parses and renders templates itself to resolve `static(...)` from
  `<views root>/dist/assets.json`, falling back to the logical `/static/<name>`
  path when the manifest or entry is absent, and injects the
  `/insular-tokens.css` link into full-page `<head>` when built tokens exist.
- Runtime templates expose `csrf_token()` from the request-bound `RequestView`
  returned by `ControllerContext::view()` (2026-12-28, card main-0042). It
  returns the session's CSRF token, generating one if needed, or `null` when
  rendering outside a request context; templates write the hidden input with
  `value="{{ csrf_token() }}" :if="csrf_token()"` so an absent token renders
  nothing. The helper returns only the token because insular escapes `{{ … }}`
  output and its `:html` directive replaces an element's children rather than
  emitting a bare fragment.
- `render_page("name", props)` and `render_component("tag", props)` helpers convert any `Serialize` type into `insular::Value`.
- Handlers return `Page` (full page) or `Fragment` (partial). Both carry `Vec<mrk::Node>` until the framework converts them to an HTTP response, so peninsular can:
  - Apply the site layout at the framework level.
  - Run middleware that transforms the AST (CSRF meta tags, nonce attributes, tracing IDs).
  - Render HTMX/salt-bridge requests as fragments without the layout.
  - Cache the AST for static-ish pages and stringify per request only when needed.
- Layout wrapping uses an insular template with a `<slot>` for v0.1. Framework-level AST layout injection is a future optimization.
- `IntoResponse` for Axum lives in `peninsular::axum` and is gated by the `axum` feature.
- Built view assets mounted automatically (2026-12-28, card main-0039):
  `Application` installs a router fallback serving `<views root>/dist/static/*`
  at `/static/*`, `<views root>/dist/insular-tokens.css` at
  `/insular-tokens.css`, and the logical names in `dist/assets.json` mapped to
  their built files; app routes always win over the fallback and missing `dist`
  or manifest answers 404 per request. `TestApp` inherits the mount.
- Runtime salt bundles (2026-12-28, card main-0045): after rendering a full
  page, Peninsular collects salt usage from the rendered node tree with
  `insular::view_engine::metadata_from_nodes`, generates the tree-shaken bundle
  through `insular::salt_assets`, writes `salt-<hash>.js` under
  `<views root>/dist/`, and injects `<script type="module"
  src="/salt-<hash>.js">` before `</body>` when usage is non-empty; empty usage
  injects nothing and writes no file. Bridge links/forms and `:bridge-stream`
  usage flow through insular's scanner into the bundle. Fragments never get the
  script. The asset fallback serves top-level `/salt-<hex>.js` files from
  `dist` as `text/javascript` without listing them in `assets.json`.
- Runtime component scripts (2026-12-28, card main-0046): the manifest resolves
  `/components/<stem>.js` and `/components/<stem>.css` logical URLs to their
  hashed built files, and the asset fallback serves `/components/...` from
  `<views root>/dist/components` as `text/javascript`/`text/css`, rejecting
  traversal and answering 404 for missing files. Full pages use insular's
  public `component_assets::plan_page_assets` on the parsed page and layout to
  find regular components with `.ts`/`.js` siblings, resolve each logical
  script URL through the manifest, and inject `<script type="module"
  src="...">` before `</body>`; components without scripts add nothing,
  fragments never carry the tags, and a missing manifest/dist keeps logical
  URLs without panicking.
- Asset routes mounted automatically:
  - `/islands/*` — island JS/CSS and generated `.view.js`.
  - `/salt-<hash>.js` — tree-shaken Salt bundles served from `dist`.
- Development live reload (2026-12-28, card main-0044): in the development
  environment, full pages inject a `<script data-peninsular-reload>` before
  `</body>` that opens `GET /__peninsular/dev/events` and calls
  `location.reload()` on the event. The route streams `text/event-stream`
  (via `axum::response::sse` with a `tokio_stream::wrappers::ReceiverStream`)
  and polls the mtime/size of `dist/assets.json`,
  `dist/insular-tokens.css`, and the `dist/.reload` stamp every 250 ms; a pure
  `assets_changed` comparison decides when to send `data: reload`. Missing
  `dist` keeps the stream open with keep-alives and emits when the build
  appears. `peninsular dev` (2026-12-28, card main-0043) runs insular's
  build/watch loop in-process through `insular::dev::watch` and increments
  `dist/.reload` after every build outcome (Built or Failed) so template-only
  rebuilds trigger the browser reload; Peninsular never watches the views tree
  itself. Fragments/partials never carry the script, and non-development
  environments omit both the script and the route.
- In dev, templates are read from disk on each request. In release, the engine may cache parsed templates.

## Controller and routing strategy

- A `Controller` trait exposes async actions: `index`, `show`, `new`, `create`, `edit`, `update`, `destroy`.
- `Application::new(config).await?.resource::<PostsController>()` generates RESTful routes.
- Plain Axum handlers remain first-class via `Application::route("/health", get(health))`.
- Controllers live in `src/controllers/`.

## Configuration

`Peninsular.toml`:

```toml
[application]
name = "my_app"
env = "development"

[server]
bind = "127.0.0.1:3000"

[database]
url = "sqlite:./db/development.db"
auto_migrate = true

[views]
root = "app/views"
default_layout = "application"

[sessions]
secret_key = "..."   # or read from env PENINSULAR_SECRET_KEY
cookie_name = "peninsular_session"
```

Environment-specific overrides from `config/development.toml`, `config/production.toml`, and `.env`.

## Error handling

- One `peninsular::Error` enum covering DB, view, validation, auth, and not-found cases.
- `impl IntoResponse` returns:
  - HTML error page using `app/views/pages/error.html` in production.
  - Detailed diagnostic page in development.

## Testing strategy

- Unit tests inside `crates/peninsular`.
- Integration tests in `examples/hello/tests/` using `TestApp` with an in-memory SQLite database.
- Every M0 feature has at least one integration test.

## Dependencies

Workspace dependencies:

- `axum` 0.8
- `sqlx` with `runtime-tokio`, `sqlite`
- `tokio`
- `tokio-stream` 0.1 (already in the dependency graph through `sqlx`; used for the development SSE receiver stream)
- `insular` 0.6.0-alpha.15 (crates.io; `peninsular-cli` enables its `site` feature for view builds)
- `mrk` 0.11.1 (crates.io); `mrk-css` 0.3.1 resolves transitively through `insular`
- `serde`, `serde_json`
- `tracing`
- `thiserror`
- `tower` 0.5 (used by `TestApp` and controller routing)
- `tower-http`
- `tower-cookies`
- `cookie` (signed session cookies)
- `sha2` (deriving 32-byte session keys)
- `dotenvy`
- `clap` (for CLI)
- `anyhow` (for CLI)

## M0 implementation status

Implemented:

- Workspace with three crates.
- `config` — `Peninsular.toml`, env overrides, `.env`.
- `db` — SQLite pool, migration runner.
- `model` — `Model` trait + `#[derive(CrudModel)]` (SQLite-only in M0).
- `controller` — `Controller` trait with RESTful routes.
- `view` — `insular::ViewEngine` wrapper.
- `error` — central `Error` enum with `IntoResponse`.
- `app` — `Application` builder (session/cookie/trace layers installed by default).
- `testing` — `TestApp` harness.
- `session` — signed cookie sessions + flash messages.
- `csrf` — token generation and validation.
- `auth` — `Authenticate` trait + sign-in/sign-out/current-user helpers.
- `hello` example with model, controller, views, migrations, and integration tests.
- `peninsular-cli` commands: `new`, `dev`, `serve`, `migrate`, `generate` (controller, model, migration, scaffold).

Still pending for M0:

- Nothing. M0 is complete.

## Open questions for M0 implementation

1. `Peninsular.toml` vs `peninsular.toml` — mirror Cargo's capitalized convention. **Decision:** `Peninsular.toml`.
2. Default SQLite pragmas: WAL, synchronous=NORMAL, cache_size=-64000. **Decision:** locked.
3. Controller file layout: one file per controller or one file per action? **Decision:** one file per controller.

## Recent divergences from original design

- `Config` now stores `project_root` so `Application::new` can resolve migrations and views relative to the loaded config root instead of `std::env::current_dir()`.
- `View::load` takes the view-root directory directly rather than the project root; the framework passes `config.views_root`.
- `Controller` actions return `impl Future<Output = Result<Response, Error>> + Send` instead of `async fn` so generated route handlers satisfy Axum's `Handler` trait.
- `peninsular dev` is the development server (2026-12-28, card main-0043): it requires `Peninsular.toml` and `Cargo.toml`, applies pending migrations, runs the initial view build and in-process watch loop through `insular::dev::watch` (peninsular-cli enables insular's `site` feature; the runtime crate keeps it off), starts `cargo run` and propagates its exit code, prints the bind URL, and increments `dist/.reload` after every build outcome. A failed startup build prints its diagnostics and exits non-zero before starting the app; Ctrl-C shuts the watch, kills the child, and exits cleanly. `peninsular serve` is the production entry: it applies migrations and runs the app from a release build (`cargo run --release`, or the built `target/release/<name>` binary when present), with no view build, watcher, or reload, exiting with the app's status. This replaces the main-0040 `peninsular serve` development loop and its peninsular-side mtime watcher.
- The temporary `[patch.crates-io]` pointing `insular` at `../insular/crates/insular` (2026-12-28, card main-0043) was removed for the 0.1.0-alpha.2 release (2026-12-29) once insular `0.6.0-alpha.4` published with `insular::dev`; the 0.1.0-alpha.4 release (2026-12-30) removed the local path dependency and resolves `insular = "0.6.0-alpha.5"` from crates.io. A second temporary patch (2026-12-30, main-0054) carried precompiled TSX initial state until insular-0162 published; it was removed for the 0.1.0-alpha.5 release and the workspace resolves `insular = "0.6.0-alpha.6"` from crates.io.
- The `peninsular-cli` binary target is named `peninsular` (for the command-line UX) and has `doc = false` to avoid a workspace doc collision with the `peninsular` library crate.
- Multi-model transactions were moved from M2 to M1 and implemented via `ControllerContext::transaction` using `SqlxTransaction`.
- Typed primary keys (2026-12-31, card main-0065): `SqlxModel` no longer requires `Model<Id = i64>`; a model may use a transparent newtype such as `#[derive(sqlx::Type)] #[sqlx(transparent)] struct UserId(i64);` and both repository insert paths decode `last_insert_rowid()` as `T::Id` on the same connection or transaction.

## M1 plan — persistence layer

Status: implemented on 2026-11-09.

### Goal

Controllers must not talk to models or the database directly. All persistence goes through a `Repository<T>` trait, with a default SQLx implementation.

### New / changed modules

- `repository` — `Repository<T: Model>` trait + `SqlxRepository<T>` default implementation.
  - `find_by_id`, `find_all(Query) -> Paginated<Vec<T>>`, `insert`, `update`, `delete`, `count`, `count_with_query`.
  - `Query { filters, order, pagination }`, `Filter`, `FilterValue`, `Order`, `Direction`, `Pagination { page: u32, per_page: u32 }`, and `Paginated<T> { items: T, total: i64, page: u32, per_page: u32 }`.
  - `SqlxRepository<T>::transaction` for single-model transactions.
      - `ControllerContext::transaction` for multi-model transactions via `SqlxTransaction`.
  - `SqlxModel` trait generated by `#[derive(CrudModel)]` supplies SQLite-specific bindings while `Model` stays dialect-agnostic.
- `app` — `ControllerContext` replaces `AppState` as the controller action argument.
  - Exposes `config`, `view`, `session`, and `repository<T>()`, and `transaction(...)`.
  - Does **not** expose `db` directly.
- `model` — `Model` trait stripped to metadata (`TABLE_NAME`, `PRIMARY_KEY`, `COLUMNS`, `NON_PK_COLUMNS`) + `id`/`set_id`.
- `controller` — trait actions receive `ControllerContext` instead of `AppState`.
- `config` — add `default_per_page: u32` (default `25`, overridable via `PENINSULAR_DEFAULT_PER_PAGE`).

### Decisions

- `Repository<T>` is a trait so controllers depend on an interface, not an implementation.
- `SqlxRepository<T>` is the default SQLite implementation; Postgres support is deferred.
- `Model` is dialect-agnostic; `SqlxModel` carries the SQLite `FromRow` bound and binding helpers.
- Transactions in M1 include both single-model `SqlxRepository::transaction` and multi-model `ControllerContext::transaction`.
- `Query` is the single argument to `find_all`; it supports filters, ordering, and optional pagination. `Query::all()` returns every record; `Query::paginated(page, per_page)` returns a single page. Controllers use `ctx.config.default_per_page` when they want the configured default.
- Middleware layers are applied in `Application::router()` and `Application::run()` after all routes are mounted, ensuring controllers see `Extension<Session>`.

## Post-M2 roadmap and known gaps

The framework covers the happy path for M0–M2. The following areas are
deliberately deferred and should be revisited soon:

### View pipeline deferred work

- `PageMiddleware` trait and registration hook for AST transformations
  (CSRF meta tags, nonce attributes, tracing IDs, user-theme classes).
- Framework-level layout AST injection: parse the layout once, clone per
  request, and inject the handler's `mrk::Node` tree into a `<slot>` instead of
  stringifying twice.

### Auth hardening

Status: implemented on 2026-11-09.

- Password reset flow with secure tokens.
- Session listing and revocation via `SqlxSessionStore`.
- CSRF edge cases: safe-method rejection, double-submit cookie support, token
  rotation on login, and `SameSite` cookie guidance.
- Rate limiting for sign-in, sign-up, and password reset endpoints via
  `RateLimiter`.

### Email interface

Status: implemented on 2026-11-09.

`EmailSender` trait with dev backends that write to stdout or disk, plus a null
backend for tests. Production backends (SMTP, SendGrid, etc.) implement the
trait.

### Validation

Status: implemented on 2026-11-09.

`Validation` bag and `Validate` trait with helpers for required fields, length,
email format, matching confirmations, ranges, and custom rules.

### Query ergonomics

Status: implemented on 2026-11-09.

`Repository::find_all` takes a `Query` with filters, ordering, and pagination.
`count_with_query` returns the filtered total. SQLite-only in M1; Postgres
support is deferred.

### Internationalization (i18n)

Status: implemented on 2026-11-09.

TOML-based locale catalogs loaded from `config/locales/<locale>.toml`, nested-key
flattening, default locale config, and key fallback.

### Broader framework surface

Rails encodes decades of edge cases that Peninsular has not reached yet:

- Admin interface scaffolding.
- WebSockets / server-sent events.
- Full-text search and advanced query scopes.
- Postgres support behind `Repository<T>`.

## Background job architecture

Status: design locked on 2026-11-09; implementation complete.

- Jobs are Rust structs implementing `Job` (metadata/serialization) and
  `Perform` (execution logic).
- The job queue lives in a dedicated SQLite database, separate from the
  application database. `Config.jobs_database_url` defaults to the app URL with
  `_jobs` inserted before the `.db` extension.
- `Application` maintains two database pools: `db` for app data and `jobs_db`
  for the queue. `ControllerContext::enqueue` writes to `jobs_db`.
- The dedicated `src/bin/jobs.rs` worker binary connects to
  `config.jobs_database_url` and polls `peninsular_jobs`.
- Schema creation is lazy: the worker and enqueue path ensure the
  `peninsular_jobs` table exists on first use.

## View pipeline architecture

Status: design locked on 2026-11-09; implementation in progress.

### Goal

Controllers should return typed view values (`Page` or `Fragment`) that carry the `mrk::Node` AST until the framework produces the final HTTP response. This lets peninsular apply layouts, run AST middleware, and handle HTMX partials without changing handler code.

### Core types

- `peninsular::view::Page` — `Vec<mrk::Node>`, optional title, status code.
- `peninsular::view::Fragment` — `Vec<mrk::Node>`, status code.
- `peninsular::view::PageOrFragment` — enum for handlers that branch on `HX-Request`.

Both types are framework-neutral. Axum conversion lives in `peninsular::axum` behind the `axum` feature.

### Layout wrapping

v0.1 uses an insular layout template with a `<slot>`:

1. Handler returns `Page::from_template(site, "pages/user.html", props)?`.
2. Framework renders the layout template (`layouts/app.html`) with props plus a `body` slot containing the page's rendered HTML.

This keeps layout composition inside insular. Because `Page` carries the AST, a future optimization can parse the layout once and inject the AST directly instead of stringifying twice.

### Middleware on the AST

Middleware receives `&mut Page` plus request headers and can mutate the AST before stringification. Example: inject a CSRF `<meta>` tag or request-scoped nonce attributes. Fragment middleware is deferred until a concrete use case appears.

### HTMX / salt-bridge partials

`wants_fragment(headers)` returns true when `HX-Request`, `X-Insular-Bridge`, or `X-Insular-Component` is present. A handler can return `PageOrFragment` so the same route serves full pages and partial component renders.

### Decisions

- `Page` and `Fragment` are peninsular types; insular stays framework-neutral.
- Layout is an insular template with a slot for v0.1.
- Axum `IntoResponse` is gated by the `axum` feature so the core library is testable without a server runtime.
