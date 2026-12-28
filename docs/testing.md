# Testing

Peninsular includes a Rails-style testing harness for integration and unit
tests, plus a CLI command that wraps `cargo test`, coverage reports, and watch
mode.

## Directory layout

New Peninsular apps scaffold these directories under `tests/`:

```
tests/
  controllers/   # request-level tests for each controller
  models/        # repository and model tests
  integration/   # cross-cutting feature tests
```

`peninsular generate controller` and `peninsular generate model` emit tests in
the matching directories.

## Running tests

```bash
# Run the full suite
peninsular test

# Filter by test name
peninsular test posts

# Watch and re-run on changes (requires cargo-watch)
peninsular test --watch

# Generate an HTML coverage report (requires cargo-llvm-cov)
peninsular test --coverage

# Open the coverage report after generating it
peninsular test --coverage --open
```

Coverage is scoped to application code only; the `peninsular`,
`peninsular-macros`, and `peninsular-cli` crates are excluded by default.

## `TestApp`

`peninsular::TestApp` boots an isolated application against an in-memory SQLite
database. Use it to write controller tests without touching the configured
database.

```rust
use peninsular::TestApp;
use my_app::controllers::posts::PostsController;

#[tokio::test]
async fn lists_posts() {
    let app = TestApp::new_in(".")
        .await
        .unwrap()
        .resource::<PostsController>();

    let response = app.get("/posts").await.unwrap();

    response.assert_ok().assert_contains("Posts");
}
```

`TestApp` provides request helpers that return a `TestResponse`:

- `get(path)`
- `post(path, json_body)`
- `post_form(path, form_body)`
- `put(path, json_body)`
- `delete(path)`

`TestResponse` exposes assertion helpers:

- `assert_ok()`
- `assert_created()`
- `assert_not_found()`
- `assert_redirect(location)`
- `assert_contains(text)`
- `assert_does_not_contain(text)`
- `assert_header(name, value)`

It also has accessors `status()`, `headers()`, `body()`, `text()`, and `json()`.

## Seeding fixtures

Use `TestApp::seed` to load test data with a repository inside an integration
test:

```rust
let app = TestApp::new_in(".").await.unwrap();

app.seed(|repo| Box::pin(async move {
    let mut post = Post { id: 0, title: "Hello".into(), body: "World".into() };
    repo.insert(&mut post).await
})).await.unwrap();
```

`TestApp::run_seed` calls the application's own `seeds::run` hook — the same
hook `peninsular seed` runs — against the test database:

```rust
app.run_seed(|db| Box::pin(my_app::seeds::run(db))).await.unwrap();
```

For unit tests that do not need a full `TestApp`, use `peninsular::test_database()`:

```rust
#[tokio::test]
async fn counts_records() {
    let db = peninsular::test_database().await.unwrap();
    let mut repo = peninsular::SqlxRepository::<Post>::new(&db);

    assert_eq!(repo.count().await.unwrap(), 0);
}
```

## Unit tests

Model metadata and pure functions can be tested with ordinary `#[test]`
functions. Repository tests should use `test_database()` or `TestApp::seed` so
they stay isolated.

## Required tools

- `cargo-llvm-cov` for coverage: `cargo install cargo-llvm-cov`
- `cargo-watch` for watch mode: `cargo install cargo-watch`

The CLI prints an install hint if either binary is missing.
