# Peninsular Architecture

Status: M0 design locked on 2026-11-09.

Peninsular is a personal, Rails/Django-inspired web framework for Rust. It sits on top of Axum, SQLx, SQLite/Postgres, and the `insular` HTML component library.

## Goals

- Let a solo developer spin up a server-rendered web app in minutes.
- Favor convention over configuration (directory layout, naming, defaults).
- Keep SQLite as the happy path while making a future Postgres migration possible.
- Expose Axum escape hatches everywhere so the framework never boxes you in.

## Non-goals

- Competing with generic full-stack frameworks (Django, Rails, Laravel).
- Admin interface, background jobs, or mailers in M0.
- Frontend SPA support beyond what `insular` islands already provide.

## Locked decisions

| # | Decision | Notes |
|---|---|---|
| 1 | Workspace with three crates in M0 | `peninsular` (lib), `peninsular-macros` (proc macros), `peninsular-cli` (binary). |
| 2 | SQLite primary, Postgres migration path | SQLx compiled with both `sqlite` and `postgres` features. |
| 3 | Dialect-specific migrations | `migrations/sqlite/` and `migrations/postgres/`; framework picks by URL scheme. |
| 4 | Repository trait + `#[derive(CrudModel)]` | Explicit SQLx queries underneath; derive removes boilerplate. |
| 5 | View root at `app/views/` | Subdirectories: `pages/`, `components/`, `layouts/`. |
| 6 | Small CLI in M0 | `peninsular new`, `serve`, `migrate`, `generate`. |
| 7 | Built-ins in M0 | Cookie sessions + flash, CSRF tokens, dev/prod error pages, auth scaffold (trait + route hook). |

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
│   ├── sqlite/
│   │   └── 001_initial.sql
│   └── postgres/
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
- `controller` — `Controller` trait, resource routing, request/response helpers.
- `view` — `insular::ViewEngine` wrapper, render helpers, asset routes.
- `session` — cookie sessions and flash messages.
- `csrf` — token generation and validation.
- `auth` — `Authenticate` trait and login/logout route scaffold.
- `error` — central `Error` type and `IntoResponse` error pages.
- `app` — `Application` builder that composes router, state, middleware.
- `testing` — `TestApp`, in-memory DB fixtures, request helpers.

### `crates/peninsular-macros`

- `#[derive(CrudModel)]` on structs with `#[table = "..."]` and `#[primary_key]`.
- `#[controller]` and `#[action]` for routing.

### `crates/peninsular-cli`

- `peninsular new <name>` — scaffold a new app.
- `peninsular serve` — run with dev defaults and hot reload of templates.
- `peninsular migrate` — run pending migrations.
- `peninsular generate <scaffold|controller|model|migration>` — code generators.

## Database strategy

- Use `sqlx::query!` / `query_as!` macros for compile-time checked SQL.
- `DATABASE_URL` drives which driver loads:
  - `sqlite:./db/development.db` → SQLite with WAL, normal sync, 64MB cache.
  - `postgres://...` → Postgres.
- Migrations live under `migrations/<dialect>/NNN_name.sql`. The migration runner scans the folder matching the connection URL scheme and applies pending files in order.
- In development, `peninsular serve` runs migrations automatically unless `auto_migrate = false` in `Peninsular.toml`.
- IDs are newtypes: e.g. `struct UserId(i64);`. The framework provides a `Id<T>` newtype to reduce repetition.

## View strategy

- `ViewEngine::load(app_root.join("app/views"))` at startup.
- `render_page("name", props)` and `render_component("tag", props)` helpers convert any `Serialize` type into `insular::Value`.
- Asset routes mounted automatically:
  - `/islands/*` — island JS/CSS and generated `.view.js`.
  - `/salt/{hash}` — tree-shaken Salt bundles.
  - `/static/*` — files from `public/`.
- In dev, templates are read from disk on each request. In release, the engine may cache parsed templates.

## Controller and routing strategy

- A `Controller` trait exposes async actions: `index`, `show`, `new`, `create`, `edit`, `update`, `destroy`.
- `Application::routes().resource("posts", PostsController)` generates RESTful routes.
- Plain Axum handlers remain first-class via `Application::routes().route("/health", get(health))`.
- Controllers live in `src/controllers/` or `app/controllers/` depending on the generator.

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
- `sqlx` with `runtime-tokio`, `sqlite`, `postgres`
- `tokio`
- `insular` (local path)
- `serde`, `serde_json`
- `tracing`, `tracing-subscriber`
- `thiserror`
- `tower-http`
- `tower-cookies`
- `dotenvy`
- `clap` (for CLI)

## Open questions for M0 implementation

1. `Peninsular.toml` vs `peninsular.toml` — mirror Cargo's capitalized convention.
2. Default SQLite pragmas: WAL, synchronous=NORMAL, cache_size=-64000.
3. Controller file layout: one file per controller or one file per action?

Next step: scaffold the workspace and write the first failing tests for `config` and `db`.
