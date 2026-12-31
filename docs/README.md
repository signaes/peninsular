# peninsular documentation

This directory contains user-facing guides for building apps with Peninsular.
Locked design decisions and milestone plans live in
[`ARCHITECTURE.md`](../ARCHITECTURE.md).

- [Architecture overview](./architecture.md) — how the crates, app lifecycle,
  and request flow fit together.
- [Quick start](./quick-start.md) — create, configure, and run your first
  Peninsular app.
- [Models and repositories](./models-and-repositories.md) — deriving `Model`,
  using `Repository<T>`, pagination, count, and transactions.
- [Controllers](./controllers.md) — `Controller` trait, `ControllerContext`,
  RESTful routing, and plain Axum escape hatches.
- [Views](./views.md) — rendering `insular` pages and components.
- [Testing](./testing.md) — `TestApp`, fixtures, coverage, and the `peninsular test` CLI.
- [Patterns](./patterns.md) — copy-paste recipes for CRUD, migrations, transactions, and tests.
- [Configuration](./configuration.md) — `Peninsular.toml`, environment-specific
  overrides, and environment variables.
- [Background jobs](./jobs.md) — defining, enqueueing, and running Solid
  Queue-style background jobs.
- [CSRF protection](./csrf.md) — synchronizer tokens, double-submit cookies,
  and safe-method rejection.
- [Password resets](./password_resets.md) — secure token-based password reset
  flow.
- [Agent skills](./skills.md) — bundled agent skills and the
  `peninsular skills install` command.
