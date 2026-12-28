# Quick start

## Install the CLI

```sh
cargo install peninsular-cli --version 0.1.0-alpha.1
```

## Create an app

```sh
peninsular new my_app
cd my_app
```

This scaffolds:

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
│   ├── lib.rs
│   ├── seeds.rs
│   └── bin/
│       └── seed.rs
└── public/
```

## Migrate and seed

Apply pending migrations and populate the development database:

```sh
peninsular migrate
peninsular seed
```

`peninsular seed` runs the app-owned hook in `src/seeds.rs` through the
`src/bin/seed.rs` binary: it loads `Peninsular.toml`, applies pending
migrations, calls `seeds::run(&db)`, prints the returned `SeedReport`, and
exits non-zero if the hook returns an error.

The application owns the data: write seeds with typed models and repositories,
not raw SQL files. The hook must be idempotent — running `peninsular seed`
twice must leave the database in the same state (for example, skip records
that already exist or use an upsert). `TestApp::run_seed` calls the same hook
in tests.

## Run the server

```sh
cargo run
```

The default bind address is `127.0.0.1:3000`. Edit `Peninsular.toml` to change
it.

## Add a resource

Generate a scaffold (model, controller, migrations, and views):

```sh
peninsular generate scaffold post title:string body:string
```

This creates:

- `app/models/post.rs` with a `Post` model.
- `app/controllers/posts.rs` with a `PostsController`.
- `migrations/sqlite/002_create_posts.sql`.
- Views under `app/views/posts/`.

Mount the controller in `src/main.rs`:

```rust
use peninsular::{Application, Config};
use my_app::controllers::posts::PostsController;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let config = Config::load().expect("failed to load configuration");
    let app = Application::new(config)
        .await
        .expect("failed to create application")
        .resource::<PostsController>();

    app.run().await.expect("server failed");
}
```

Run migrations and start the server:

```sh
cargo run
```

## Next steps

- Read [`models-and-repositories.md`](./models-and-repositories.md) for CRUD,
  pagination, and transactions.
- Read [`controllers.md`](./controllers.md) for routing and `ControllerContext`.
- Read [`views.md`](./views.md) for rendering with `insular`.
