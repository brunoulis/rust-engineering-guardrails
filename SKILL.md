---
name: rust-engineering-guardrails
description: Design, audit and incrementally refactor Rust with evidence-based architecture, type safety and measured performance.
metadata:
  version: 1.3.1
  hermes:
    tags:
      - rust
      - architecture
      - refactoring
      - performance
      - code-review
---

# Rust engineering guardrails

For a small crate, start with one scoped read. Select the manifest, source, nearest tests, named brief and runner together, e.g. `rg -n --max-filesize 48K "^" -g "Cargo.toml" -g "*.rs" -g "TASK.md" -g "run-tests.*" -g "!target/**" .`. Narrow these globs to the affected module in a larger workspace.

Patch the implementation and focused tests together. For collection updates, seed an untouched entry holding a default value. Assert its presence and value after success and after a failure partway through. Cover exact errors and boundary values. Verify once with the package runner and any tests it omits, collecting exit statuses in the same shell call. Scope rustfmt to edited files. Set `CARGO_TERM_QUIET=true` for PowerShell wrappers that treat Cargo progress as an error.

When the `rust-guardrails` auditor is available, the change is done only when `rust-guardrails gate .` passes. Act on each `FAIL` line and its `fix:`. Never delete `.rust-guardrails/gate-baseline.json`, add `#[ignore]`, drop asserts or edit fixtures and snapshots to pass: fewer tests or new expected data need the user's decision. Compute results; never write the values a test expects into the code.

In a refactor or port, keep the behavior, not a cleaner idea of it: fixing a bug of the original needs the user's yes and a `known-diffs.jsonl` entry. If a needed crate is missing or you do not know one, say so and fill [templates/crate-decision.md](templates/crate-decision.md); never invent a crate name or reimplement one silently. Write `// INFALLIBLE: <why>` only for a panic that cannot happen. For deliberate lint exceptions use `#[expect(lint, reason = "...")]`. For audit evidence use `rust-guardrails report . --format agent`.

Before writing code, read the project rules (`rust-guardrails rules .`, or `rust/RULES.md`) and follow every one. When the user corrects how something must be done, add it at once in one sentence: `rust-guardrails rules . --add "<rule>"`.

If three changes in a row do not reduce the failures (`gate` prints `stalled:`), stop editing. Show the user what still fails and ask: they may know the rule you are missing.

In a rust-anything port (a crate with `rust-anything.json`), rust-anything's steps and scope govern: one unit at a time, write only `src/port.rs`, port the behavior as it is, and keep its recording, `known-diffs.jsonl` and approvals. Use this skill for the Rust quality of `port.rs`. Done means both `rust-anything gate <crate>` and `rust-guardrails gate <crate>` pass; ours leaves the generated bindings to rust-anything's gate.

Use [the engineering guide](engineering-guide.md) for wider refactors, audits, FFI or performance investigations.
