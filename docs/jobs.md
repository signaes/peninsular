# Background jobs

Peninsular includes a Solid Queue-style job queue built on a dedicated SQLite
table. Jobs are plain Rust structs that are serialized to JSON and executed by a
separate worker process.

> v1 is SQLite-only. Other databases return `JobError::UnsupportedDialect`.

## Generating a job

Use the CLI to scaffold a job:

```bash
peninsular generate job SendEmail
```

This creates:

- `src/jobs/send_email.rs` — the `SendEmail` struct and its `Perform` impl.
- `src/jobs.rs` — registers the job in the application's registry.
- `tests/jobs/send_email_test.rs` — basic metadata and perform tests.

## Defining a job

A job is two traits:

- `Job` — metadata and serialization. Derive it with `#[derive(Job)]`.
- `Perform` — the async execution logic you implement.

```rust
use peninsular::jobs::{Job, Perform, JobError};
use peninsular_macros::Job;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Job)]
#[job(queue = "default", max_attempts = 5)]
struct SendEmail {
    to: String,
    subject: String,
}

impl Perform for SendEmail {
    async fn perform(self) -> Result<(), JobError> {
        // send the email
        Ok(())
    }
}
```

`#[job(...)]` accepts:

- `queue = "..."` — defaults to `"default"`.
- `max_attempts = N` — defaults to `5`.

## Enqueueing jobs

From a controller, use `ControllerContext::enqueue`:

```rust
ctx.enqueue(SendEmail {
    to: "user@example.com".into(),
    subject: "Welcome".into(),
}).await?;
```

To place a job on a specific queue, use `ctx.enqueue_on(queue, job).await?`.

## Running the worker

A Peninsular app generated with `peninsular new` includes a `src/bin/jobs.rs`
binary. Run it with:

```bash
peninsular jobs
# or directly:
cargo run --bin jobs
```

The worker polls `peninsular_jobs`, claims one job at a time atomically, and
executes it through the registered `Perform` implementation.

## Registering jobs

Generated apps include a `src/jobs.rs` file where you register every job type:

```rust
use peninsular::jobs::JobRegistry;

pub fn register_all(registry: &mut JobRegistry) {
    registry.register::<SendEmail>();
}
```

Unregistered jobs claimed by a worker are marked failed immediately.

## Configuration

Add a `[jobs]` section to `Peninsular.toml`:

```toml
[jobs]
# Optional: defaults to the app database URL with `_jobs` appended before
# the `.db` extension, e.g. `sqlite:./db/development_jobs.db`.
database_url = "sqlite:./db/development_jobs.db"
queues = ["default", "mailers"]
concurrency = 4
poll_interval = 5
retry_delays = [0, 30, 300, 1800]
```

- `database_url` — separate database for the job queue. Keeping jobs in their
  own SQLite file isolates the worker from the application database.
- `queues` — queues the worker monitors.
- `concurrency` — maximum jobs running at once.
- `poll_interval` — seconds between polls when no work is available.
- `retry_delays` — backoff in seconds between attempts. Falls back to the last
  value when attempts exceed the list length.

The worker binary connects to `config.jobs_database_url`; controllers enqueue
jobs through the same dedicated database.

## Testing

Use `peninsular::jobs::drain_once` in tests to process every claimable job once
and assert on side effects:

```rust
use peninsular::jobs::{drain_once, JobRegistry};

let mut registry = JobRegistry::new();
registry.register::<SendEmail>();

ctx.enqueue(SendEmail { ... }).await?;
let processed = drain_once(&db, &registry, &[String::from("default")]).await?;
assert_eq!(processed, 1);
```

## Retry and failure handling

When `Perform::perform` returns `Err`, the worker records the error, increments
`attempts`, and reschedules the job using `retry_delays`. After `max_attempts`
the job is marked `failed` and will not be retried.
