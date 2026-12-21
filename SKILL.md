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

For a small crate, start with one scoped read. Select the manifest, source, nearest tests, named brief and runner together, e.g. `rg -n --max-filesize 48K "^" -g "Cargo.toml" -g "*.rs" -g "TASK.md" -g "run-tests.*" -g "!target/**" .`. Narrow these globs to the affected module in a larger workspace.

Patch the implementation and focused tests together. For collection updates, seed an untouched entry holding a default value. Assert its presence and value after success and after a failure partway through. Cover exact errors and boundary values. While iterating, run the narrowest check that answers the question in seconds: one named test, with fakes for external services. Verify once with the package runner and any tests it omits, collecting exit statuses in the same shell call. Scope rustfmt to edited files. Set `CARGO_TERM_QUIET=true` for PowerShell wrappers that treat Cargo progress as an error. On memory- or disk-constrained machines, run Cargo checks sequentially via `scripts/run-guardrails.sh` (or `run-guardrails.ps1`) / `--low-memory`; keep active caches warm while sweeping stale or temporary `target/` caches with `scripts/clean-cache.sh --sweep` (outside read-only audits).

When the `rust-guardrails` auditor is available, the change is done only when `rust-guardrails gate .` passes. Act on each `FAIL` line and its `fix:`. Never delete `.rust-guardrails/gate-baseline.json`, add `#[ignore]`, drop asserts or edit fixtures and snapshots to pass: fewer tests or new expected data need the user's decision. Compute results; never write the values a test expects into the code.

In a refactor or port, keep the behavior, not a cleaner idea of it: fixing a bug of the original needs the user's yes and a `known-diffs.jsonl` entry. A fix that only makes the output match, by copying expected data or stubbing a real service, is provisional: say so, and the user decides whether it ships. If a needed crate is missing or you do not know one, say so and fill [templates/crate-decision.md](templates/crate-decision.md); never invent a crate name or reimplement one silently. Write `// INFALLIBLE: <why>` only for a panic that cannot happen. For deliberate lint exceptions use `#[expect(lint, reason = "...")]`. For audit evidence use `rust-guardrails report . --format agent` (or add `--changed` / `--changed-base REF` while iterating to scan only modified and untracked `.rs` files, `--format pr` for compact GitHub PR comments, `watch .` for incremental delta polling, and `gate --runner cargo|nextest|auto` when `cargo-nextest` is desired).

Before writing code, read the project rules (`rust-guardrails rules .`, or `rust/RULES.md`) and follow every one. When the user corrects how something must be done, add it at once in one sentence: `rust-guardrails rules . --add "<rule>"`.

If three changes in a row do not reduce the failures (`gate` prints `stalled:`), stop editing. Show the user what still fails and ask: they may know the rule you are missing.

In a rust-anything port (a crate with `rust-anything.json`), rust-anything's steps and scope govern: one unit at a time, write only `src/port.rs`, port the behavior as it is, and keep its recording, `known-diffs.jsonl` and approvals. Use this skill for the Rust quality of `port.rs`. Done means both `rust-anything gate <crate>` and `rust-guardrails gate <crate>` pass; ours leaves the generated bindings to rust-anything's gate.

In a fast-anything port (a crate under `.fast/ports/<id>/`), its loop governs: read `TASK.md` and `rust/RULES.md`, write only `src/lib.rs` (Python, Node/TS) or `src/port.rs`, keep function and module names, never edit the recordings or the original function, and enable only after `fast-anything verify <id>` passes. Done means `fast-anything verify <id>` and `rust-guardrails gate .fast/ports/<id>` both pass. To choose: one hot pure function swapped in place, fast-anything; a unit, module, batch or whole app, or intended differences, rust-anything; never both for one function. With both tools in one repository, `rust-guardrails gate .` at its root must pass too: only there do `port-overlap` and `fast-anything-sync` run.

Hand off in the [five-line format](references/agent-workflow.md#standard-deliverable): scope, change, checks, performance, risks; the full record is for deep refactors and risky changes. Use [the engineering guide](engineering-guide.md) for wider refactors, audits, FFI or performance investigations.

## References

Read only the one the task needs; load another when evidence calls for it. Mode: [audit](modes/audit.md), [implement](modes/implement.md), [refactor](modes/refactor.md) or [deep-refactor](modes/deep-refactor.md); domain emphasis: [profiles](profiles/README.md).

- [refactoring](references/refactoring.md): quality triage and scoped incremental refactoring of existing code.
- [implementation-quality](references/implementation-quality.md): the smallest complete change with existing facilities.
- [architecture](references/architecture.md): ownership, borrow checker failures, data model, arenas and IDs.
- [crate-boundaries](references/crate-boundaries.md): before splitting or adding crates.
- [type-safety](references/type-safety.md): newtypes, typestate, validated values, error contracts.
- [performance](references/performance.md): hot loops, allocations, profiling, benchmarks, compile time.
- [concurrency](references/concurrency.md) and [async-reliability](references/async-reliability.md): channels, locks, Tokio; cancellation, bounded queues, shutdown.
- [parity](references/parity.md): ports, migrations, differential tests, `known-diffs.jsonl`, trap inputs.
- [verification](references/verification.md) and [verification-intelligence](references/verification-intelligence.md): Clippy, tests, CI; when Miri, Loom, properties, mutation testing or sanitizers apply.
- [ffi](references/ffi.md): cross-language ownership, ABI and layout, unwind, unsafe boundaries.
- [native-layout](references/native-layout.md): native windows and Rust-rendered UI that can clip or overlap.
- [anti-patterns](references/anti-patterns.md): short bad/good examples. [source-cases](references/source-cases.md): before replacing working locks, clones, admission limits or scoped borrows.
- [agent-workflow](references/agent-workflow.md): planning, independent review, handoff.
- Policies: [security and supply chain](policies/security-supply-chain.md), [continuous refactoring](policies/continuous-refactoring.md), [project profile](policies/project-profile.md), [source scope](policies/source-scope.md), [evidence assessment](policies/evidence-assessment.md). Origins: [sources](references/sources.md).
