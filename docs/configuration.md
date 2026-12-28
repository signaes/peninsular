# Configuration

Peninsular loads configuration from `Peninsular.toml` in the project root.
Environment-specific overrides and `.env` files are loaded automatically.

## `Peninsular.toml`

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
secret_key = "change-me-in-production"
cookie_name = "peninsular_session"
secure_cookies = true
```

## Environment-specific overrides

Place files under `config/`:

```
config/
├── development.toml
├── test.toml
└── production.toml
```

Values in `config/<env>.toml` override values in `Peninsular.toml`.

The environment is determined by, in order:

1. `PENINSULAR_ENV` or `APP_ENV` environment variable.
2. `application.env` in `Peninsular.toml`.
3. Defaults to `development`.

## `.env` files

`.env` and `.env.<env>` files in the project root are loaded automatically.

## Environment variables

These environment variables override config file values:

| Variable | Overrides |
|---|---|
| `PENINSULAR_ENV` | `application.env` |
| `PENINSULAR_DATABASE_URL` | `database.url` |
| `PENINSULAR_BIND` | `server.bind` |
| `PENINSULAR_SECRET_KEY` | `sessions.secret_key` |
| `PENINSULAR_COOKIE_NAME` | `sessions.cookie_name` |
| `PENINSULAR_SECURE_COOKIES` | `sessions.secure_cookies` |
| `PENINSULAR_DEFAULT_PER_PAGE` | `application.default_per_page` |
| `PENINSULAR_DEFAULT_LOCALE` | `i18n.default_locale` |

## `default_per_page`

The default page size for `Repository::find_all` pagination:

```toml
[application]
default_per_page = 25
```

Defaults to `25`. Values of `0` are rejected and fall back to `25`.

## Seeding

Seed data is application-owned: `src/seeds.rs` exposes
`pub async fn run(db: &Database) -> Result<SeedReport, SeedError>` and is
called by `peninsular seed` (through `src/bin/seed.rs`) after pending
migrations are applied. Use typed models and repositories rather than raw SQL
files, and keep the hook idempotent: running `peninsular seed` twice must leave
the database in the same state.

## `default_locale`

The default locale for translations loaded from `config/locales/`:

```toml
[i18n]
default_locale = "pt-BR"
```

Defaults to `en`.
