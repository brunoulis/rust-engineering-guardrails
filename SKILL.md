---
name: rust-engineering-guardrails
description: Use when writing, reviewing, auditing, refactoring, porting or debugging Rust, including crates and Cargo workspaces, borrow-checker errors, API and type design, async and concurrency, unsafe/FFI, Clippy findings and Rust performance claims.
license: MIT
metadata:
  version: 1.7.0
  family: engineering-guardrails
  hermes:
    tags:
      - rust
      - architecture
      - refactoring
      - performance
      - code-review
---

# Rust engineering guardrails

**Simplicity first — concrete types, flat modules, minimal hops:** write direct, concrete Rust with plain structs and free functions before introducing `trait FooService`/`FooRepository` wrappers, `Row → Entity → DTO` double-mappers, pass-through functions, factories, DI containers, or speculative workspace crates. Keep each request, command, or operation readable top-to-bottom in under 30 seconds (direct `sqlx`/query or concrete store is already the repository); start at Level 0 of the [Progressive Structure Ladder](references/architecture.md#progressive-structure-ladder) and pass the [Abstraction Budget Gate](references/implementation-quality.md#abstraction-budget-gate) before adding a new trait, layer, or crate. Preserve zero-cost newtypes, `Result<T, E>`, RAII guards, and safe wrappers over `unsafe`/FFI whenever they enforce real invariants. In repos with existing layers, keep their convention and copy the simplest sibling.

Start with one scoped read (manifest, source, nearest tests, brief/runner; narrow globs to the affected module in large workspaces). Patch code and focused tests together: seed an untouched default entry for collection updates (assert it after success and partial failure), and cover exact errors and boundaries. Iterate with the narrowest `cargo check` / `cargo clippy` (prefer over `cargo build` until running or packaging); verify once with the package runner, scoping `rustfmt` to edited files. Set `CARGO_TERM_QUIET=true` when PowerShell wrappers treat Cargo progress as errors. On tight RAM/disk (or new-project setup), run Cargo sequentially via `scripts/run-guardrails.sh` (or `.ps1`) / `--low-memory`, sweep stale `target/` caches with `scripts/clean-cache.sh --sweep` (never during read-only audits), and follow [build/disk hygiene](references/verification.md#build-speed-memory-and-disk-cache-hygiene) (`[profile.dev]` debuginfo, optional `sccache`/fast linkers).

Done means `gate` passes. Run the auditor through this skill's own wrapper, by its full path, from the project:

```sh
<this skill's folder>/scripts/run-guardrails.sh gate .    # PowerShell: scripts\run-guardrails.ps1 gate .
```

The wrapper uses the bundled auditor and builds it on first use (about a minute), so `rust-guardrails` missing from PATH is not a reason to skip it. Every `rust-guardrails <command>` in these files means this wrapper. `gate` builds the project and runs its tests: in a read-only audit or on untrusted code use `report` instead. Mark the gate UNVERIFIED only when the wrapper itself cannot run, and quote its error.

Never delete `.rust-guardrails/gate-baseline.json`, add `#[ignore]`, drop asserts, edit fixtures/snapshots, or hardcode expected test values to pass. Follow `rust-guardrails rules .` (`rust/RULES.md`) before editing; add user corrections immediately via `rules . --add "<rule>"`. If `gate` prints `stalled:`, stop and show the user what still fails.

In refactors or ports, preserve behavior (intended diffs need user approval + `known-diffs.jsonl`; flag provisional stub/fixture fixes). Never invent crate names—use [templates/crate-decision.md](templates/crate-decision.md). Use `// INFALLIBLE: <why>` only for impossible panics and `#[expect(lint, reason = "...")]` for deliberate lint exceptions. For `rust-anything` or `fast-anything` ports, follow [parity](references/parity.md#tool-governed-ports-rust-anything-and-fast-anything).

**Token budget:** never print `--format json`, `markdown`, or `guardrails` to stdout to read them yourself—use `report . --format agent` (with `--changed` / `--changed-base REF`), `trace . --format agent` (to inspect handler hops and `PINBALL_INDIRECTION`), `watch .`, or `gate`, and pass `--output FILE` for CI/PR artifacts (`--format pr` for PR comments).

**Orchestration:** stay single-agent for focused single-module edits; for multi-crate audits, multiple independent failure classes, parallel worktree writers, or changes needing independent review (public API, concurrency, `unsafe`/FFI, deep refactor), load [agent-workflow](references/agent-workflow.md) for topology choice, the 6-field worker brief (`--write-scope` + `--no-update-baseline`), integration gating, and compaction recovery.

Hand off with the [five-line format](references/agent-workflow.md#standard-deliverable) (scope, change, checks, performance, risks); use the [full record](references/agent-workflow.md#full-record) for a deep refactor or a change to a public API, serialization, unsafe/FFI, concurrency or a release. Use [engineering-guide.md](engineering-guide.md) only for wider audits, FFI, or performance investigations.

## References

Load only what the task needs. Mode: [audit](modes/audit.md), [implement](modes/implement.md), [refactor](modes/refactor.md), [deep-refactor](modes/deep-refactor.md); domain: [profiles](profiles/README.md).

- [refactoring](references/refactoring.md): triage and scoped refactors
- [implementation-quality](references/implementation-quality.md): minimal complete changes
- [architecture](references/architecture.md): ownership, borrows, arenas/IDs
- [crate-boundaries](references/crate-boundaries.md): splitting/adding crates
- [type-safety](references/type-safety.md): newtypes, typestate, errors
- [performance](references/performance.md): hot loops, profiling, benchmarks
- [concurrency](references/concurrency.md), [async-reliability](references/async-reliability.md): locks, channels, cancellation
- [parity](references/parity.md): ports, `known-diffs.jsonl`, tool-governed ports
- [verification](references/verification.md), [verification-intelligence](references/verification-intelligence.md): Clippy, Miri, Loom, properties
- [ffi](references/ffi.md): ABI, unwind, unsafe boundaries
- [native-layout](references/native-layout.md): native UI layout/clipping
- [anti-patterns](references/anti-patterns.md), [source-cases](references/source-cases.md): bad/good examples and retained code
- [agent-workflow](references/agent-workflow.md), [subagents](references/subagents.md): planning, subagent roles/isolation, harness tools, review, handoff
- Policies: [security](policies/security-supply-chain.md), [continuous-refactoring](policies/continuous-refactoring.md), [project-profile](policies/project-profile.md), [source-scope](policies/source-scope.md), [evidence-assessment](policies/evidence-assessment.md). Origins: [sources](references/sources.md).

## Companion skills

When installed alongside this core skill, load the matching sibling companion skill for native GPUI desktop UIs:

- `rust-gpui-guardrails`: GPUI, GPUI Kit, `gpui-component`, `gpui-fast`, and embedded overlay forks (such as `gpui_overlays` on Flutter hosts) — entity state, async executors, virtualization, focus/a11y, Taffy layout, panic boundaries, transparent overlays, and deterministic tests.
- `rust-gpui-design-system`: desktop theme tokens, `rem` scale, control semantics, spatial rhythm, and desktop chrome vs `WindowKind::Overlay` HUD canvas boundaries.
