# Architecture overview

Peninsular is a small, opinionated web framework that sits on top of
[Axum](https://github.com/tokio-rs/axum), [SQLx](https://github.com/launchbadge/sqlx),
SQLite/Postgres, and the [`insular`](https://github.com/signaes/insular) HTML
component library. It is inspired by Ruby on Rails and Django: convention over
configuration, a clear request lifecycle, and escape hatches everywhere.

## Crate responsibilities

The workspace contains three crates:

- `crates/peninsular` — the framework library. Public modules:
  - `config` — load `Peninsular.toml`, environment overrides, `.env`.
  - `db` — SQLx pool construction and dialect-specific migrations.
  - `model` — the dialect-agnostic `Model` trait.
  - `repository` — the `Repository<T>` trait and the default SQLite
    `SqlxRepository<T>`.
  - `controller` — the `Controller` trait and RESTful routing.
  - `view` — `insular::ViewEngine` wrapper.
  - `session` — signed cookie sessions and flash messages.
  - `csrf` — token generation and validation.
  - `auth` — `Authenticate` trait and sign-in/sign-out helpers.
  - `error` — central `Error` enum with `IntoResponse`.
  - `app` — `Application` builder and `ControllerContext`.
  - `testing` — `TestApp` harness.
- `crates/peninsular-macros` — `#[derive(CrudModel)]` and future proc macros.
- `crates/peninsular-cli` — the `peninsular` binary.

## Request lifecycle

1. Axum receives a request.
2. `TraceLayer` logs the request.
3. `CookieManagerLayer` provides signed cookies.
4. `session_layer` loads the session from a signed cookie and inserts
   `Extension<Session>`.
5. The controller route handler builds a `ControllerContext` from `AppState` and
   the request `Session`.
6. The controller action uses `ctx.repository::<T>()` for persistence and
   `ctx.view()` for rendering.
7. `session_layer` persists the session back to the response if it changed.

## Persistence layer

Controllers never talk to the database or models directly. They depend on the
`Repository<T>` trait, and the default `SqlxRepository<T>` is SQLite-only in M1.

The `Model` trait is metadata-only (`TABLE_NAME`, `PRIMARY_KEY`, `COLUMNS`,
`NON_PK_COLUMNS`, `Id`, `id()`, `set_id()`). The `#[derive(CrudModel)]` macro
also generates `SqlxModel`, which supplies SQLite-specific `FromRow` and binding
helpers. This split keeps `Model` dialect-agnostic so a future Postgres
repository can live alongside `SqlxRepository`.

## Design documents

Locked decisions are recorded in [`ARCHITECTURE.md`](../ARCHITECTURE.md). Read it
before proposing changes to conventions.
