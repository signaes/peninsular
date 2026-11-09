# AGENTS.md — working agreement

`peninsular` is a personal web framework for Rust, built on Axum, SQLx, SQLite/Postgres, and the `insular` view library. `ARCHITECTURE.md` is the specification reference for locked decisions.

## Start here

1. Read `ARCHITECTURE.md` for the current design and locked decisions.
2. Load the `coding-styleguide` skill. Load `rust` for language work.
3. Check the current milestone in `ARCHITECTURE.md` and `git log`.
4. Write the test first, then the implementation.

## Working rules

- **Do not re-litigate decisions silently.** If reality forces a change, update `ARCHITECTURE.md` with the date and reason.
- **Do not stall on new decisions.** Pick a default, record it in `ARCHITECTURE.md`, and continue.
- **Do not expand scope.** Ideas that are good but out of scope go to an "Out of scope / future" section in `ARCHITECTURE.md`.
- **Keep the tree green.** Run the checks below before handing off.
- **Write the test first.** Every new behavior needs an executable test.
- **Update `ARCHITECTURE.md`.** Record divergences and mark decisions as implemented.

## Checks

Run the standard checks with `just`:

```sh
just check
```

Or with the shell script (no extra tools required):

```sh
./scripts/check.sh
```

Both run:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```

Optionally run `cargo machete` to detect unused dependencies.

## Rust rules

### Compilation and lint

- Code must compile without any warnings.
- Code must be clear of any Clippy warnings.
- `cargo machete` must not find any unused dependencies.
- `cargo fmt --check` must confirm file formatting.

### Documentation

- All public functions and types must have RustDoc comments.
- All modules MUST have a RustDoc header describing what they do.
- Use `#![deny(missing_docs)]` on library crates.

### Structure

- Prefer `lib.rs` and `main.rs` to be simple.
- `lib.rs` should export functions and types and include strong module documentation; actual implementations belong in additional modules.
- Prefer small files/modules to one large file. One file per major type is best.
- Use a Rust workspace and share dependencies as workspace dependencies when possible.
- Use a layered design.

### Code style

- Avoid nested `if` statements. Prefer early returns, `match` arms, guard clauses, or small helper functions to keep the happy path left-aligned and readable.

### Database and services

- Database access belongs in one crate module, with one module per file.
- No bare identity types in Rust or exposed by the data module. Use newtypes:
  `fn add_author(author_id: AuthorId, book_id: BookId)` instead of
  `fn add_author(author_id: i32, book_id: i32)`.

## Review checklist

- [ ] Tests were written before the implementation and cover the new behavior.
- [ ] New public items and modules have RustDoc.
- [ ] No new dependency without an entry in `ARCHITECTURE.md`.
- [ ] `ARCHITECTURE.md` reflects what was actually built.
- [ ] Code-review was performed before finishing; style regressions were addressed.
