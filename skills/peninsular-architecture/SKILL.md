---
name: peninsular-architecture
description: "Use when designing, reviewing, or extending an application built on Peninsular: keep the domain pure, put workflows behind ports, adapt persistence and transport at the edges, and verify behaviour with fake ports and integration tests."
version: 0.1.0
---

# Peninsular application architecture

Peninsular provides transport, views, persistence and test harnesses. Application code owns the domain and the workflows; this skill is the shape of that code.

## When to use
- Designing a new feature or reviewing a diff in an app built on Peninsular.
- Deciding where a type, invariant, query, validation rule or error belongs.
- Changing a workflow, repository adapter, controller, CLI command or job.

## When not to use
- Framework internals or generators; this skill describes application code.
- Pure Axum handlers with no domain logic; use Peninsular's own API docs.

## Dependency rule
Dependencies point inward. The domain core depends only on the standard library and application types. Workflows depend on domain types and declare the ports they need. Adapters implement ports and depend inward; controllers, CLI commands and jobs are inbound adapters that call workflows. Views are outbound adapters.

```
controllers / cli / jobs / models -> workflows -> domain
                                       -> ports <- models (implements)
```
Nothing in `src/domain` imports controller, view, sqlx, axum, serde or Peninsular error types. Persistence ignorance is a compile-time property, not a convention. Domain types carry no SQLx or framework derives; domain functions never return `peninsular::Error`.

## Module layout
| Path | Responsibility |
|---|---|
| `src/domain/` | Pure types, value objects, aggregates, invariants, domain errors and small pure decisions. |
| `src/workflows/` | Commands, results/events and functions taking ports. No SQL, HTTP, templates or global state. |
| `src/workflows/*.rs` or `src/ports/` | Port traits declared by the workflow side and implemented by adapters. |
| `src/models/` | Row structs (`sqlx::FromRow`, `peninsular::CrudModel`), row-to-domain conversion, port adapters holding `&Database` or `SqlxRepository`. |
| `src/controllers/` | HTTP boundary: extract form, validate, call workflow, map result and errors. |
| `src/cli/` and `src/bin/` | Command-line and worker binaries; parse input, build adapters, call workflows, map exit codes. |
| `src/views.rs` | Embedded view engine (`peninsular::embed_views!`) and view setup. |
| `src/jobs.rs` | Job structs and registry registration. |

Migrations live in `migrations/sqlite/NNN_name.sql`; templates live under `app/views/` (`pages/`, `components/`, `layouts/`).

## Domain types
Identifiers are newtypes. Validate on construction; expose a value accessor rather than the field when the invariant matters.
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupId(i64);
impl GroupId {
    pub fn new(raw: i64) -> Result<Self, DomainError> {
        if raw <= 0 { return Err(DomainError::InvalidId); }
        Ok(Self(raw))
    }
    pub fn value(self) -> i64 { self.0 }
}
```
Peninsular's `CrudModel` accepts a newtype primary key that derives `sqlx::Type` with `#[sqlx(transparent)]`. Either share that id type with row models or convert between a pure domain id and a row id at the boundary, in one direction only. Never put SQLx derives on an aggregate.

Value objects validate and normalize in their constructor; fields stay private so an invalid value cannot exist past construction.

```rust
pub struct Email(String);
impl Email {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let trimmed = raw.trim();
        if !trimmed.contains('@') || !trimmed.contains('.') {
            return Err(DomainError::InvalidEmail);
        }
        Ok(Self(trimmed.to_lowercase()))
    }
    pub fn as_str(&self) -> &str { &self.0 }
}
```
Prefer a choice enum to a boolean (`pub enum Role { Owner, Member }`). Where a transition only goes one way, encode the state in the type: `Post<Draft>` has `fn publish(self) -> Post<Published>`; `Post<Published>` exposes no way back. Aggregates keep invariants in constructors and methods:

```rust
pub struct Group { id: GroupId, name: GroupName, members: Vec<UserId> }
impl Group {
    pub fn new(id: GroupId, name: GroupName, owner: UserId) -> Self {
        Self { id, name, members: vec![owner] }
    }
    pub fn add_member(&mut self, user: UserId) -> Result<(), DomainError> {
        if self.members.contains(&user) { return Err(DomainError::AlreadyMember); }
        if self.members.len() >= 100 { return Err(DomainError::GroupFull); }
        self.members.push(user);
        Ok(())
    }
}
```
## Workflows
A workflow takes a command and its ports as parameters and returns a result and/or events. It returns events instead of publishing them or enqueueing side effects; the boundary decides what to do with them. A workflow never builds SQL, takes a `Repository<T>`, reads the clock or environment, or returns a transport type. I/O runs before and after the pure decision, never inside it.

```rust
pub trait GroupStore: Send + Sync {
    fn load_group(&self, id: GroupId) -> impl Future<Output = Result<Option<Group>, PortError>> + Send;
    fn load_user_by_email(&self, email: &str) -> impl Future<Output = Result<Option<User>, PortError>> + Send;
    fn save_group_with_membership(&self, group: &Group, user: UserId) -> impl Future<Output = Result<(), PortError>> + Send;
}

pub async fn add_member<S: GroupStore>(cmd: AddMember, store: &S) -> Result<Vec<Event>, WorkflowError> {
    let Some(mut group) = store.load_group(cmd.group_id).await.map_err(WorkflowError::Port)?
    else { return Err(WorkflowError::GroupNotFound); };
    let Some(user) = store.load_user_by_email(cmd.email.as_str()).await
        .map_err(WorkflowError::Port)? else { return Err(WorkflowError::UserNotFound); };
    group.add_member(user.id()).map_err(WorkflowError::Domain)?;
    store.save_group_with_membership(&group, user.id()).await.map_err(WorkflowError::Port)?;
    Ok(vec![Event::MemberAdded { group_id: group.id(), user_id: user.id() }])
}
```
## Ports vs repositories
Ports are workflow-shaped: `load_group`, `load_user_by_email`, `save_group_with_membership`, `is_member`. Peninsular's `Repository<T>`, `Query`, `Filter`, `SqlxRepository` and `SqlxTransaction` are the adapter toolkit that implements ports, not an interface the domain or workflow depends on. Keep row models and conversions in `src/models/`; map `sqlx`/`DbError` into one opaque port error at the adapter edge. Typed filters convert explicitly (`.0` or an app `impl From<UserId> for FilterValue`).

Unit tests use hand-written fake ports with no database and no HTTP. The transaction rule is aggregate atomicity:

- Inside controllers, use `ctx.transaction(async |tx| { ... }).await?`; it commits on `Ok` and rolls back on `Err`. `SqlxRepository::transaction` covers a single model.
- Outside controllers, Peninsular does not yet expose a `Database::transaction` entry point; adapters holding `&Database` currently need a single SQLx transaction on the pool (`let Database::Sqlite(pool) = db;`) around all writes for one command, or must keep the aggregate in one model. Never split one aggregate's invariant across two transactions.

## Boundary
Wire types are edge structs: `#[serde(default)]` on optional form fields, `csrf_token: String`, and `impl HasCsrfToken`. Extract with `CsrfForm<T>`, never bare `Form<T>`, for state-changing HTML forms.

```rust
#[derive(Debug, Deserialize)]
pub struct NewPostForm {
    pub csrf_token: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
}
impl HasCsrfToken for NewPostForm {
    fn csrf_token(&self) -> &str { &self.csrf_token }
}
```
Validate every field in one pass with `Validation`, collecting all errors before anything runs. `errors_by_field()` keeps the field map for a 422 re-render with the submitted values; `into_result()` currently flattens messages into `Error::Validation(String)` with status 422, so build props from the bag before consuming it, never by parsing the flattened string. Only after wire validation passes, construct domain values through their validating constructors and call the workflow. Map the workflow result explicitly to the response.

## Output gate
Build view props and JSON payloads explicitly with `ctx.view().render_page("posts/show", props)?` or a dedicated serialize struct. Never hand an aggregate or row model to a template or serializer: private fields such as password hashes or internal ids would leak, and templates/APIs would pin storage shape. For views, forms, CSRF and template helpers, consult Peninsular docs `views`, `controllers` and `csrf`.

## Error layers
Each workflow owns a small domain/application error enum; ports return one opaque error type (for example `PortError`, never `DbError` or a SQLx type). One mapping function per transport translates outward; handlers do not invent status codes case by case. Keep status codes and user text out of the domain.

| Outcome | Controller response | Logging |
|---|---|---|
| Wire field errors | 422 re-render with submitted values and field errors | none |
| Domain not found | 404 | info |
| Conflict (already exists) | 409 | info |
| Persistence/port failure | 500 generic message | error with cause |
| Unauthorized / forbidden | 401 / 403 | security event |

Peninsular's `Error` has `NotFound`, `Validation(String)`, `Unauthorized`, `Forbidden` and `Internal`; it has no conflict variant, so the controller mapper builds the 409 response directly. Never put database or I/O text in a user-facing response; log it with `tracing`.

## Transport adapters
- **Controllers**: extract with `CsrfForm<T>`, validate, call the workflow, render with `ctx.view()`, persist through `ctx.repository::<T>()` or `ctx.transaction`, enqueue with `ctx.enqueue`. Consult Peninsular docs `controllers` and `csrf`.
- **CLI**: Peninsular has no app subcommand trait. Shape is a binary under `src/cli/` or `src/bin/` that parses arguments, loads config, connects `Database::connect`, runs migrations if it owns them, builds the adapter over `&db`, calls the workflow and maps errors to exit codes and stderr. See the generated `src/bin/seed.rs`; consult Peninsular docs `quick-start`, `patterns` and `configuration`.
- **Jobs**: a `#[derive(Job)]` struct implementing `Perform` is a boundary: perform calls the same workflow with an adapter over the database. Register it in `src/jobs.rs`; enqueue with `ctx.enqueue`/`ctx.enqueue_on`. Consult Peninsular docs `jobs`.

## Testing
- Domain invariants: table tests per rule, accepted and rejected inputs, ordinary `#[test]`.
- Workflows: hand-written fake ports, no database and no HTTP; pure decision functions need no runtime, async workflows use `#[tokio::test]` without a database.
- Adapters: `peninsular::test_database()` for an isolated SQLite pool, apply migrations with `db.run_migrations(project_root)` and exercise repository/transaction paths.
- HTTP: `TestApp::new_in(".")` with `.resource::<Controller>()`, `get`/`post_form`/`put`/`delete` and `TestResponse` assertions (`assert_ok`, `assert_contains`, `status`); seed with `app.seed` or `app.run_seed`.
- Never weaken or delete a test to make the suite green: fix the code or report a wrong test. Adversarial inputs (empty, malformed, hostile) must return errors rather than panic.

## Async discipline
CPU-bound or blocking work (bcrypt password hashing, PDF/image export, large file work) runs in `tokio::task::spawn_blocking`; async handlers only orchestrate I/O. Never hold a `std::sync` guard across `.await`: scope it so it drops before the await or use a `tokio::sync` lock when awaiting under it. Port traits are `Send + Sync` and return `Send` futures, matching Peninsular's `Repository`, `Perform` and `Controller` signatures.

## Review checklist
- [ ] Dependencies point inward; `src/domain` imports no sqlx, axum, serde, view or Peninsular error types.
- [ ] Identifiers and value objects are newtypes with validating constructors and opaque fields.
- [ ] Choice enums replace booleans; one-way transitions use type state.
- [ ] Aggregate invariants live in constructors/methods; illegal states cannot be built.
- [ ] Workflows take command plus ports (generic `S`), return results/events; no publication, query builder or `Repository` in the signature.
- [ ] Port traits are workflow-shaped, `Send + Sync`, return `Send` futures and use an opaque error type.
- [ ] Row models, row conversions and port adapters stay in `src/models`; typed id conversion goes one way only.
- [ ] Wire boundary uses `#[serde(default)]`, `CsrfForm`/`HasCsrfToken`, validates all fields in one pass and re-renders 422 with values and `errors_by_field()`.
- [ ] Output gate builds explicit props or JSON; no aggregate or row model reaches a template or serializer; private fields are absent.
- [ ] One error mapper per transport follows the status table; conflict is 409, persistence is 500 with logging, no database text reaches a user.
- [ ] Multi-model writes use `ControllerContext::transaction`; aggregate atomicity holds outside controllers.
- [ ] CPU-bound work uses `spawn_blocking`; no `std::sync` guard is held across an await.
- [ ] Tests cover invariants in tables, workflows with fake ports, adapters with `test_database`, HTTP with `TestApp`; no test was weakened.
- [ ] Transport details were checked against Peninsular docs rather than guessed.
