# Patterns

Copy-paste recipes for common Peninsular tasks.

## Scaffold a complete CRUD resource

```sh
peninsular generate scaffold post
```

This creates:

- `src/models/post.rs` and updates `src/models.rs`.
- `src/controllers/posts.rs` and updates `src/controllers.rs`.
- `migrations/sqlite/NNN_create_posts.sql` and `migrations/postgres/NNN_create_posts.sql`.

Edit the migration, then run:

```sh
peninsular migrate
```

## Write a migration

SQLite (`migrations/sqlite/NNN_create_posts.sql`):

```sql
CREATE TABLE posts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
```

Postgres (`migrations/postgres/NNN_create_posts.sql`):

```sql
CREATE TABLE posts (
    id SERIAL PRIMARY KEY,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

Run pending migrations:

```sh
peninsular migrate
```

## Define a model

```rust
use peninsular::CrudModel;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, CrudModel)]
#[table = "posts"]
pub struct Post {
    #[primary_key]
    pub id: i64,
    pub title: String,
    pub body: String,
}
```

## Use a repository in a controller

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
}
```

## Run a multi-model transaction

```rust
ctx.transaction(async |tx| {
    let mut post = Post { id: 0, title: "Hello".into(), body: "World".into() };
    tx.insert(&mut post).await?;

    let mut tag = Tag { id: 0, post_id: post.id, name: "rust".into() };
    tx.insert(&mut tag).await?;

    Ok(post)
})
.await?;
```

The transaction commits on `Ok` and rolls back on `Err`.

## Add an integration test

Create `tests/controllers/posts_test.rs`:

```rust
use peninsular::TestApp;
use my_app::controllers::posts::PostsController;

#[tokio::test]
async fn index_returns_ok() {
    let app = TestApp::new_in(".")
        .await
        .unwrap()
        .resource::<PostsController>();

    let response = app.get("/posts").await.unwrap();

    response.assert_ok();
}
```

Seed data before a test:

```rust
app.seed(|repo| Box::pin(async move {
    let mut post = Post { id: 0, title: "Hello".into(), body: "World".into() };
    repo.insert(&mut post).await
})).await.unwrap();
```

## Read a config value in a controller

```rust
let per_page = ctx.config().default_per_page;
```

## Use sessions and flash

```rust
ctx.session().set("user_id", user.id.to_string());
ctx.session().flash("Post created.");
```

Read flash in a later action:

```rust
let message = ctx.session().take_flash();
```

## Add a custom error variant

In `crates/peninsular/src/error.rs`:

```rust
#[error("payment failed: {0}")]
PaymentFailed(String),
```

Then map it in the action:

```rust
.map_err(|err| Error::PaymentFailed(err.to_string()))?
```

## Run the standard checks

```sh
just check
```

Or manually:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```
