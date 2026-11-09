# Quick start

## Install the CLI

```sh
cargo install --path crates/peninsular-cli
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
│   └── lib.rs
└── public/
```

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
- `migrations/sqlite/002_create_posts.sql` and a Postgres counterpart.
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
