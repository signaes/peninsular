---
name: peninsular-rust
description: Use when writing or reviewing Rust in a Peninsular app or the framework, covering types, errors, public API, async discipline, tests, and lint gates.
version: 0.1.0
---

# Peninsular Rust

Rules for Rust in a Peninsular application or the framework itself. Peninsular is
a Rust 2024 web framework on Axum, SQLx, SQLite, and the `insular` view library;
the MSRV is pinned by `rust-version` in `Cargo.toml`.

## When to use

Use for Rust in a Peninsular app (domain types, controllers, repositories, jobs,
views, tests) and for changes to Peninsular or crates following these rules. Not
for template, CSS, or migration-only edits, nor general Rust syntax questions.

## Types first

- Newtype every identifier or unit that can be confused with another; validate in the constructor and keep fields private.
- Prefer an enum, even a two-variant one, over a bool or sentinel string; prefer `Option`/`Result` combinators over nested `match`.
- `From`/`TryFrom` for conversions, `TryFrom` when conversion can fail; many optional parameters use a builder or a config struct with `Default`.
- Type-state for one-way transitions (`Draft<Post>` to `Published<Post>`).
- Keep row models (`#[derive(sqlx::FromRow, peninsular::CrudModel)]`, `#[table = "..."]`, one `#[primary_key]`) in adapters and convert to domain types at the boundary.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct PostId(pub i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

impl Title {
    pub fn parse(raw: &str) -> Result<Self, TitleError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 200 {
            return Err(TitleError::Length);
        }
        Ok(Self(trimmed.to_string()))
    }
}
```

## Errors

- `thiserror` per layer; the domain names its failures, adapters keep native database or I/O errors.
- Opaque boxed source (`Box<dyn std::error::Error + Send + Sync>`) at adapter boundaries when variants must not leak.
- `#[from]` only where one natural source exists; otherwise map explicitly. Preserve the chain with `#[source]`.
- `Display` is the user or log message; never debug-format internals.
- No `unwrap`/`expect` outside tests or documented invariants. Panics mark bugs; bad input returns `Result`. The crate denies `clippy::unwrap_used` in prod.
- One mapping point per transport: `impl IntoResponse for Error` with `status_code()` and `public_message()` owns HTTP mapping. Translate between layers; never let `sqlx::Error` become a status by accident.

```rust
#[derive(Debug, thiserror::Error)]
pub enum PostError {
    #[error("post not found")]
    NotFound,
    #[error("invalid title")]
    InvalidTitle(#[source] TitleError),
    #[error("storage failure")]
    Storage(#[source] Box<dyn std::error::Error + Send + Sync>),
}
```

## Public API design

- `#[non_exhaustive]` on public enums and structs that may grow: adding a variant to an exhaustive enum, a field to a constructible struct, or a required trait method breaks callers.
- Re-export dependency types in public signatures (`sqlx`, `axum`, `insular`) so apps never pin a mismatched version.
- Seal traits apps must not implement with a private supertrait; document which traits are open extension points.
- `#[must_use]` on builders and values whose discard is a bug (`Query`, `Filter`, `Validation`).
- Accept borrowed input: `&str`, `impl AsRef<str>`, `&[T]`, `impl Into<String>` only when ownership is taken. Never `&String` or `&Vec<T>`.
- Return owned values or `impl Iterator` rather than boxed collections; default trait methods shrink the required surface (`Controller` actions default to `Error::NotFound`).
- Private by default, widen deliberately; no wildcard imports; document every public item and keep doctests compiling (blocked examples move to `examples/`); library crates deny `missing_docs`.
- Semver: pre-1.0 releases may break, but each lists breaking changes. `rust-version` is the MSRV promise: a dependency needing a newer compiler raises the floor or is pinned, and the commit says which.

```rust
mod sealed {
    pub trait Sealed {}
}

/// Closed to downstream implementors; the derive macro generates impls.
pub trait StorageBackend: sealed::Sealed {
    // ...
}
```

## Ownership and clones

- Borrow before clone; clone only when a second owner is real, and use `Arc` for intentional sharing. Prefer `&self`; `&mut self` only for real mutation.
- RAII and `Drop` for guards, handles, and temporary resources; no global mutable state or singletons; pass state through context (`ControllerContext` exposes config, session, view, repositories, jobs).
- Never hold a `std::sync` lock guard across `.await`. Use a `tokio` lock only when an await is required inside the critical section; keep critical sections minimal. Session locks recover from poisoning with `into_inner()`; keep that policy rather than adding a second one.

## Generics vs trait objects

- Default to generic parameters (static dispatch) for workflow ports and repository traits: `fn run<P: PostRepository>(ports: P)`.
- Use `dyn` only where a runtime choice exists (a job registry, a handler map); avoid over-generic bounds in public APIs.

## Async and blocking work

- CPU-bound or file-blocking work (password hashing, PDF/image rendering, large view builds) goes through `tokio::task::spawn_blocking`, never inline in a handler or CLI async fn. Handlers orchestrate I/O only.

```rust
let hash = tokio::task::spawn_blocking(move || hash_password(&raw))
    .await
    .map_err(|err| Error::Internal(format!("hash task failed: {err}")))??;
```

- Spawned tasks are structured: await them or attach them to a lifecycle with a reason; no detached fire-and-forget.
- Traits returning futures bound `Send`; the repository and controller traits already do. Add a compile-time `Send` test when adding a trait.
- The runtime database is SQLite-only (`Database::Sqlite`); do not add Postgres paths.

## Unsafe, comments, dead code

- `#![forbid(unsafe_code)]` in every library crate.
- Comments explain why (a measured fact, a quirk, a decision), never narrate the next line. Delete dead code and unused dependencies; justify each new one.

## Tests

- Unit tests in `#[cfg(test)] mod tests` beside the code; integration tests under `tests/`; library tests needing private access in `src/<module>/tests.rs`.
- Table-driven cases for every accepted and rejected shape, one named case per rule; include empty, malformed, and hostile inputs. Property tests cover round-trip `parse(emit(x))` contracts on versioned formats.
- Test behaviour, not implementation; use hand-written fakes for ports, never mocks.
- Use `TestApp::new_in(".")`, `TestApp::seed`, and `peninsular::test_database()` for request and database tests. Add `#[serial]` only when tests share a database file or filesystem state (`serial_test`), not by default.
- Never weaken or delete a test to pass; fix the code or the test and say why in the diff.

## Tooling gate

Run the project check script (`./scripts/check.sh` or `just check`) and keep
these gates green:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

- No `#[allow]` without a written reason; fix the shape instead.
- If the workspace declares `[workspace.lints.rust]` or `[workspace.lints.clippy]`, inherit per crate with `[lints] workspace = true`.
- Library crates carry `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`, and `#![cfg_attr(not(test), deny(clippy::unwrap_used))]`; binaries need not deny `missing_docs`.
- On a cadence: `cargo audit`, `cargo machete`, `cargo tree --duplicates`; review unused feature flags; silence an advisory only with a reason.
- Measure before optimizing; run the real binary or request, not only tests.

## Review checklist

- [ ] Newtypes, enums, and validating constructors replace ambiguous primitives.
- [ ] Each layer has its own error type; causes preserved; no `unwrap` in prod.
- [ ] Public enums/structs use `#[non_exhaustive]` where growth is possible.
- [ ] Dependency types in public signatures are re-exported; closed traits sealed.
- [ ] Public functions borrow input, return owned/`impl Iterator`, stay private until needed.
- [ ] Every public item is documented and doctests compile.
- [ ] No clone without a second real owner; no lock guard held across `.await`.
- [ ] Blocking or CPU-heavy work runs in `spawn_blocking`; tasks are awaited.
- [ ] No `unsafe`; comments state why; dead code and unused dependencies removed.
- [ ] Tests cover accepted and rejected shapes; fakes over mocks; `#[serial]` only for shared state.
- [ ] `./scripts/check.sh` passes: fmt, clippy `-D warnings`, tests, rustdoc `-D warnings`.
- [ ] New dependencies justified; MSRV respected; breaking changes listed.