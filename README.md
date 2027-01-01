# peninsular

A Rails/Django-inspired web framework for Rust. Built on Axum, SQLx,
SQLite, and the [`insular`](https://github.com/signaes/insular) HTML
component library.

Peninsular is intentionally small and opinionated: it wants a solo developer to
spin up a server-rendered web app in minutes, with conventions that feel
familiar from larger frameworks while staying close to Axum escape hatches.

## Status

Pre-alpha (`0.1.0-alpha.11`): the API changes between releases; expect breakage.

- **M0** — workspace, config, database connection, migrations, `Model` +
  `#[derive(CrudModel)]`, `Controller` routing, views, sessions, CSRF, auth
  scaffold, testing harness, CLI, and the `hello` example.
- **M1** — persistence layer refactor: controllers talk to repositories, not
  models or the database directly. `Repository<T>` trait with a default SQLite
  SQLx implementation, `ControllerContext`, multi-model transactions, and
  `Config::default_per_page`.
- **M2** — background job queue: Solid Queue-style SQLite table, `Job` +
  `Perform` traits, `#[derive(Job)]`, dedicated worker binary, and
  `ControllerContext::enqueue`.
- **Post-M2 (implemented)** — email sender trait with dev backends, form/model
  validation helpers, `Query` builder for repositories, TOML-based i18n,
  hardened CSRF (safe-method rejection, double-submit cookie, token rotation on
  login, `CsrfForm` extractor), and password reset flow with secure tokens,
  rate limiting, and session invalidation.
- **Future** — admin interface scaffolding, WebSockets/SSE, and full-text
  search/advanced query scopes.

## Documentation

For architecture decisions, deep-dives, and worked examples, see the
[`docs/`](./docs) directory. Locked design decisions are recorded in
[`ARCHITECTURE.md`](./ARCHITECTURE.md).

## Agent skills

The CLI embeds two agent skills — `peninsular-architecture` and
`peninsular-rust` — and installs them under `.agents/skills/<name>/SKILL.md` in
every app it scaffolds. List, install, or check them with:

```sh
peninsular skills list
peninsular skills install
peninsular skills install --check
```

See [`docs/skills.md`](./docs/skills.md) for what each skill covers.

## Quick start

Install the CLI from crates.io:

```sh
cargo install peninsular-cli --version 0.1.0-alpha.11
```

Create a new app and start the dev server:

```sh
peninsular new my_app
cd my_app
peninsular dev
```

`peninsular dev` applies migrations, builds the views into `app/views/dist`,
starts the app with `cargo run`, and keeps watching the views root in-process,
rebuilding on change and bumping `app/views/dist/.reload` after every build so
the browser reloads. `peninsular serve` is the production entry: it applies
migrations and runs the app from a release build, with no view build, watcher,
or live reload.

Open `http://127.0.0.1:3000` in your browser.

## The CLI commands

- `peninsular new <name>` — scaffold a new application.
- `peninsular convert [--name <name>]` — convert an existing insular site repository into a Peninsular application in place.
- `peninsular dev` — development server: apply pending migrations, build the views, start the app, watch and rebuild the views in-process, and live reload the browser.
- `peninsular serve` — production entry: apply pending migrations and run the app from a release build, with no view build, watcher, or reload.
- `peninsular migrate` — apply pending migrations.
- `peninsular seed` — apply pending migrations and run the app's seed hook (`src/seeds.rs`).
- `peninsular test [name]` — run tests, with optional `--watch` or `--coverage`.
- `peninsular docs [topic]` — read built-in documentation.
- `peninsular skills list` — list the bundled agent skills.
- `peninsular skills install [--check]` — install the bundled agent skills
  under `.agents/skills/`, or check them for drift without writing.
- `peninsular jobs` — run the background job worker.
- `peninsular generate controller <name>` — scaffold a controller module.
- `peninsular generate job <name>` — scaffold a background job.
- `peninsular generate model <name>` — scaffold a model module.
- `peninsular generate migration <name>` — scaffold a SQLite migration file.
- `peninsular generate scaffold <name>` — generate a model, controller,
  migrations, and views for a resource.

## Application structure

A Peninsular app looks like this:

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
├── public/
└── tests/
```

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

Environment-specific overrides live in `config/development.toml`,
`config/test.toml`, and `config/production.toml`. `.env` files are loaded
automatically.

## Models and repositories

Define a model with `#[derive(CrudModel)]`. Primary keys can be `i64` or a
transparent newtype over `i64`:

```rust
use peninsular::CrudModel;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(transparent)]
pub struct PostId(pub i64);

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, CrudModel)]
#[table = "posts"]
pub struct Post {
    #[primary_key]
    pub id: PostId,
    pub title: String,
    pub body: String,
}
```

Controllers interact with persistence through a `Repository<Post>`:

```rust
use peninsular::{Controller, ControllerContext, Error, Query, Repository};

#[derive(Clone)]
pub struct PostsController;

impl Controller for PostsController {
    fn base_path() -> &'static str { "/posts" }

    async fn index(ctx: ControllerContext) -> Result<axum::response::Response, Error> {
        let mut repo = ctx.repository::<Post>();
        let posts = repo.find_all(Query::all()).await?;
        // render with ctx.view() ...
    }
}
```

See [`docs/models-and-repositories.md`](./docs/models-and-repositories.md) for
insert, update, delete, queries, pagination, count, and transactions.

## Controllers

A controller is a `Clone + Send + Sync + 'static` type that implements the
`Controller` trait. It exposes RESTful actions (`index`, `show`, `new`, `create`,
`edit`, `update`, `destroy`) and a base path. Mount it with
`Application::resource::<MyController>()`.

Plain Axum routes remain first-class via `Application::route`.

See [`docs/controllers.md`](./docs/controllers.md).

## Validation

Validate forms and models with a `Validation` bag:

```rust
use peninsular::{Validation, Validate};

let mut validation = Validation::new();
validation.required("email", &email);
validation.email("email", &email);
validation.min_length("password", &password, 8);
validation.matches("password", &password, &confirmation, "password_confirmation");

validation.into_result()?; // returns Error::Validation on failure
```

See [`crates/peninsular/src/validation.rs`](./crates/peninsular/src/validation.rs) for the full list of helpers.

## Email

Send email through a framework trait. Dev backends write to stdout or disk so
you never need SMTP in development or tests:

```rust
use peninsular::{Email, EmailSender, StdoutEmailSender};

let email = Email::new("user@example.com", "app@example.com", "Welcome")
    .with_body("Thanks for signing up!");

StdoutEmailSender::new().send(email).await?;
```

Production backends implement the `EmailSender` trait.

## Internationalization

Load TOML locale catalogs from `config/locales/<locale>.toml`:

```toml
# config/locales/en.toml
hello = "Hello"

[users]
index.title = "All users"
```

Use them in controllers:

```rust
let title = ctx.i18n().t("users.index.title");
```

Set the default locale in `Peninsular.toml`:

```toml
[i18n]
default_locale = "pt-BR"
```

See [`docs/i18n.md`](./docs/i18n.md).

## CSRF protection

Render the session token in forms with `ControllerContext::csrf_token()`:

```rust
let page = ctx.view().render_page(
    "posts/new",
    serde_json::json!({ "csrf_token": ctx.csrf_token() }),
)?;
```

For HTML forms, use the `CsrfForm<T>` extractor to validate the token
automatically:

```rust
use peninsular::{CsrfForm, HasCsrfToken};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PostForm {
    csrf_token: String,
    title: String,
    body: String,
}

impl HasCsrfToken for PostForm {
    fn csrf_token(&self) -> &str { &self.csrf_token }
}

async fn create(CsrfForm(form): CsrfForm<PostForm>) -> Result<Response, Error> {
    // form.title and form.body are safe to use
}
```

Peninsular also supports double-submit cookies and rotates the CSRF token on
login. See [`docs/csrf.md`](./docs/csrf.md).

## Views

Views are `insular` templates. `ViewEngine::load` reads pages from
`app/views/pages/`, components from `app/views/components/`, and layouts from
`app/views/layouts/`. Controllers render through `ctx.view().render_page(...)`.

See [`docs/views.md`](./docs/views.md) and the [`insular`
documentation](https://github.com/signaes/insular).

## Database strategy

Runtime database support is SQLite only:

- `sqlite:./db/development.db` — SQLite with WAL, normal sync, and 64MB cache.

Migrations live under `migrations/sqlite/NNN_name.sql` and apply in version
order inside a transaction. Postgres support is deferred; the `Repository<T>`
trait keeps the door open for a future implementation.

In development, migrations run automatically on boot unless `auto_migrate = false`.

## Testing

`TestApp` loads configuration from a project root, swaps the database URL for a
test-scoped SQLite file, and exposes the router for `tower::ServiceExt::oneshot`
requests:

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

`TestApp` also provides `repository<T>()`, `seed(...)`, and helpers for JSON and
form requests. Run the suite with `peninsular test`, watch with
`peninsular test --watch`, and generate a coverage report with
`peninsular test --coverage`.

See [`docs/testing.md`](./docs/testing.md) for the full testing guide.

## Background jobs

Define a job, enqueue it from a controller, and run the worker binary:

```rust
use peninsular::jobs::{Job, Perform, JobError};
use peninsular_macros::Job;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Job)]
#[job(queue = "default", max_attempts = 5)]
struct SendEmail { to: String }

impl Perform for SendEmail {
    async fn perform(self) -> Result<(), JobError> {
        // send email
        Ok(())
    }
}
```

```rust
ctx.enqueue(SendEmail { to: "user@example.com".into() }).await?;
```

```sh
peninsular jobs
# or directly:
cargo run --bin jobs
```

Generate a new job with:

```sh
peninsular generate job SendEmail
```

This creates `src/jobs/send_email.rs`, registers the job in `src/jobs.rs`, and
adds a test file under `tests/jobs/send_email_test.rs`.

By default the job queue uses its own SQLite database (`development_jobs.db`)
so the worker is isolated from the application database. Override it with
`[jobs].database_url` in `Peninsular.toml`.

See [`docs/jobs.md`](./docs/jobs.md) for configuration, retries, testing, and
registry details.

## Repository structure

- `crates/peninsular` — framework library.
- `crates/peninsular-macros` — `#[derive(CrudModel)]` and future proc macros.
- `crates/peninsular-cli` — `peninsular` binary.
- `examples/hello` — demo app exercising auth, password reset, repositories, and
  background jobs.

## License

MIT
