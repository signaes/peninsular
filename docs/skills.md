# Agent skills

Peninsular ships two agent skills inside the CLI. They are embedded at build
time, so `peninsular skills install` needs no repository checkout and always
writes the copy that matches the installed CLI.

- **`peninsular-architecture`** — how to shape code in an app built on
  Peninsular: keep the domain pure, put workflows behind ports, adapt
  persistence and transport at the edges, validate at boundaries, choose error
  layers and adapters, and verify behaviour with fake ports and integration
  tests.
- **`peninsular-rust`** — Rust practices for a Peninsular app or the framework:
  types first, error handling, public API design, ownership, generics, async
  discipline, `unsafe`, tests, and the formatting, lint, and coverage gates.

## Commands

List the bundled skills with their descriptions and destination paths:

```sh
peninsular skills list
```

Install or refresh both skills in the current Peninsular app:

```sh
peninsular skills install
```

The command requires a `Peninsular.toml` in the current directory and writes
each skill to `.agents/skills/<name>/SKILL.md`, creating directories as needed.
Re-running it is idempotent.

Check for drift in CI without writing anything:

```sh
peninsular skills install --check
```

`--check` exits non-zero and lists every missing or drifted skill file, leaving
the working tree untouched. `peninsular new` and `peninsular convert` scaffold
both skill files under `.agents/skills/` in the generated app as well.