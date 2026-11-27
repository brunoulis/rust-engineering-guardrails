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

When the `rust-guardrails` auditor is available, the change is done only when `rust-guardrails gate .` passes. Act on each `FAIL` line and its `fix:`. Never delete `.rust-guardrails/gate-baseline.json`, add `#[ignore]` or drop asserts to pass: fewer tests need the user's decision. Write `// INFALLIBLE: <why>` only for a panic that cannot happen. For deliberate lint exceptions use `#[expect(lint, reason = "...")]`. For audit evidence use `rust-guardrails report . --format agent`.

Use [the engineering guide](engineering-guide.md) for wider refactors, audits, FFI or performance investigations.
