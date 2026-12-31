# Models and repositories

## Defining a model

A Peninsular model is a plain Rust struct with `#[derive(CrudModel)]`:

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

Requirements:

- `#[table = "..."]` on the struct sets `Model::TABLE_NAME`.
- Exactly one field must have `#[primary_key]`.
- The primary key type must be bindable by SQLx for SQLite: `i64` works, and
  a newtype over `i64` must derive `sqlx::Type` with `#[sqlx(transparent)]` so
  SQLx binds and decodes it like the inner value.
- Derive `sqlx::FromRow` so SQLx can map query results to the struct.

A typed primary key looks like this:

```rust
use peninsular::CrudModel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct UserId(pub i64);

#[derive(Debug, Clone, sqlx::FromRow, CrudModel)]
#[table = "users"]
pub struct User {
    #[primary_key]
    pub id: UserId,
    pub name: String,
}
```

Repositories receive `T::Id` (here `UserId`) and decode the generated primary
key after `insert` as that same type.

The `Model` trait is metadata-only:

```rust
pub trait Model: Sized + Send + Sync {
    const TABLE_NAME: &'static str;
    const PRIMARY_KEY: &'static str;
    const COLUMNS: &'static [&'static str];
    const NON_PK_COLUMNS: &'static [&'static str];
    type Id: Send + Sync + Clone;

    fn id(&self) -> Self::Id;
    fn set_id(&mut self, id: Self::Id);
}
```

The `#[derive(CrudModel)]` macro also generates `SqlxModel`, which supplies
SQLite-specific bindings. You rarely interact with `SqlxModel` directly.

## Using a repository

Controllers get a repository from `ControllerContext`:

```rust
use peninsular::{Controller, ControllerContext, Error, Query, Repository};
use axum::response::{Html, IntoResponse, Response};
use crate::models::post::Post;

#[derive(Clone)]
pub struct PostsController;

impl Controller for PostsController {
    fn base_path() -> &'static str { "/posts" }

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

`Repository<T>` methods take `&mut self`:

```rust
pub trait Repository<T: Model>: Send + Sync {
    async fn find_by_id(&mut self, id: T::Id) -> Result<Option<T>, DbError>;
    async fn find_all(&mut self, query: Query)
        -> Result<Paginated<Vec<T>>, DbError>;
    async fn insert(&mut self, model: &mut T) -> Result<(), DbError>;
    async fn update(&mut self, model: &T) -> Result<(), DbError>;
    async fn delete(&mut self, model: &T) -> Result<(), DbError>;
    async fn count(&mut self) -> Result<i64, DbError>;
}
```

## Insert, update, and delete

```rust
async fn create(mut ctx: ControllerContext) -> Result<Response, Error> {
    let mut repo = ctx.repository::<Post>();
    let mut post = Post {
        id: 0,
        title: "Hello".to_string(),
        body: "World".to_string(),
    };

    repo.insert(&mut post).await?;
    // post.id now contains the generated primary key.
    Ok(redirect_to(post))
}

async fn update(mut ctx: ControllerContext, id: i64) -> Result<Response, Error> {
    let mut repo = ctx.repository::<Post>();
    let post = Post {
        id,
        title: "Updated".to_string(),
        body: "New body".to_string(),
    };

    repo.update(&post).await?;
    Ok(redirect_to(post))
}

async fn destroy(mut ctx: ControllerContext, id: i64) -> Result<Response, Error> {
    let mut repo = ctx.repository::<Post>();
    let post = repo.find_by_id(id).await?.ok_or(Error::NotFound)?;
    repo.delete(&post).await?;
    Ok(redirect_to_index())
}
```

## Queries, pagination, and count

`find_all` accepts a [`Query`]. Use [`Query::all`] to return every record
without a `LIMIT` clause, or [`Query::paginated`] for a single page.

```rust
use peninsular::{Query, Repository};

let mut repo = ctx.repository::<Post>();
let page = repo.find_all(Query::paginated(1, 25)).await?;

println!("{} posts total, showing {} on page {}", page.total, page.items.len(), page.page);
```

Filters and ordering chain onto the builder:

```rust
let page = repo
    .find_all(
        Query::paginated(1, 25)
            .filter(Filter::eq("status", "published"))
            .filter(Filter::like("title", "%rust%"))
            .order_by("created_at", Direction::Desc),
    )
    .await?;
```

Filters take values that convert into `FilterValue`. `FilterValue` implements
`From` for `i64`, `i32`, `bool`, `String`, and `&str`; it deliberately has no
blanket conversion from application newtypes. Convert a typed id with `.0` (for
example `Filter::eq("id", user.id.0)`) or add your own conversion in the
application:

```rust
use peninsular::FilterValue;

impl From<UserId> for FilterValue {
    fn from(id: UserId) -> Self {
        FilterValue::Integer(id.0)
    }
}
```

Use `ctx.config().default_per_page` when you want the configured default:

```rust
let per_page = ctx.config().default_per_page;
let page = repo.find_all(Query::paginated(1, per_page)).await?;
```

`count` returns the total number of records:

```rust
let total = repo.count().await?;
```

## Transactions

Use `ControllerContext::transaction` for multi-model transactions. The closure
receives a [`SqlxTransaction`] context and can call repository methods directly
on it:

```rust
ctx.transaction(async |tx| {
    let mut post = Post { id: 0, title: "A".to_string(), body: "B".to_string() };
    tx.insert(&mut post).await?;

    let mut tag = Tag { id: 0, post_id: post.id, name: "rust".to_string() };
    tx.insert(&mut tag).await?;

    Ok(post)
})
.await?;
```

If the closure returns `Err`, the transaction is rolled back automatically;
otherwise it is committed. The returned value is passed through on `Ok`.

Single-model transactions are still available through
`SqlxRepository::transaction`:

```rust
let mut repo = ctx.repository::<Post>();

repo.transaction(|tx| {
    Box::pin(async move {
        let mut post = Post { id: 0, title: "A".to_string(), body: "B".to_string() };
        tx.insert(&mut post).await?;

        let found = tx.find_by_id(post.id).await?;
        assert!(found.is_some());

        Ok(())
    })
})
.await?;
```

## Migrations

Create a migration with the CLI:

```sh
peninsular generate migration create_posts
```

This scaffolds `migrations/sqlite/NNN_create_posts.sql`. Edit it to match the
model.

SQLite migrations use `?1`, `?2` placeholders.

Run pending migrations:

```sh
peninsular migrate
```

In development, migrations run automatically on boot unless `auto_migrate = false`
in `Peninsular.toml`.
