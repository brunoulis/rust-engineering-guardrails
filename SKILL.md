---
name: rust-engineering-guardrails
description: Design, audit and incrementally refactor Rust with evidence-based architecture, type safety and measured performance.
metadata:
  version: 1.4.0
  hermes:
    tags:
      - rust
      - architecture
      - refactoring
      - performance
      - code-review
---

# Rust engineering guardrails

Start with one scoped read (manifest, source, nearest tests, brief/runner; narrow globs to the affected module in large workspaces). Patch code and focused tests together: seed an untouched default entry for collection updates (assert it after success and partial failure), and cover exact errors and boundaries. Iterate with the narrowest check; verify once with the package runner, scoping `rustfmt` to edited files. Set `CARGO_TERM_QUIET=true` when PowerShell wrappers treat Cargo progress as errors. On tight RAM/disk, run Cargo sequentially via `scripts/run-guardrails.sh` (or `.ps1`) / `--low-memory` and sweep stale `target/` caches with `scripts/clean-cache.sh --sweep` (never during read-only audits).

When `rust-guardrails` is available, done means `rust-guardrails gate .` passes (supports `--runner cargo|nextest|auto`). Never delete `.rust-guardrails/gate-baseline.json`, add `#[ignore]`, drop asserts, edit fixtures/snapshots, or hardcode expected test values to pass. Follow `rust-guardrails rules .` (`rust/RULES.md`) before editing; add user corrections immediately via `rules . --add "<rule>"`. If `gate` prints `stalled:`, stop and show the user what still fails.

In refactors or ports, preserve behavior (intended diffs need user approval + `known-diffs.jsonl`; flag provisional stub/fixture fixes). Never invent crate names—use [templates/crate-decision.md](templates/crate-decision.md). Use `// INFALLIBLE: <why>` only for impossible panics and `#[expect(lint, reason = "...")]` for deliberate lint exceptions. For `rust-anything` or `fast-anything` ports, follow [parity](references/parity.md#tool-governed-ports-rust-anything-and-fast-anything).

**Token budget:** never print `--format json`, `markdown`, or `guardrails` to stdout to read them yourself—use `report . --format agent` (with `--changed` / `--changed-base REF`), `watch .`, or `gate`, and pass `--output FILE` for CI/PR artifacts (`--format pr` for PR comments).

Hand off with the [five-line format](references/agent-workflow.md#standard-deliverable) (scope, change, checks, performance, risks); use the full record only for deep refactors or risky changes. Use [engineering-guide.md](engineering-guide.md) only for wider audits, FFI, or performance investigations.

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
- [agent-workflow](references/agent-workflow.md): planning, review, handoff
- Policies: [security](policies/security-supply-chain.md), [continuous-refactoring](policies/continuous-refactoring.md), [project-profile](policies/project-profile.md), [source-scope](policies/source-scope.md), [evidence-assessment](policies/evidence-assessment.md). Origins: [sources](references/sources.md).
