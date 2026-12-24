# Agent orchestration, review, token efficiency and handoff

## Topology decision matrix

Pick the smallest topology that matches the risk and independence of the work. Multi-agent overhead is justified only when parallelism or clean-context independence pays for its tokens and merge cost.

| Situation | Topology | Why |
| --- | --- | --- |
| Focused edit (1 module, 1 root cause, low risk) | **Single agent (linear)** | Fastest turnaround; zero coordination or merge cost |
| Multi-crate audit, broad discovery, or independent checks | **Read-only fan-out** | Safe parallelism with no file contention or Cargo build locks |
| Shared contract, public API, or workspace topology change | **Sequential pipeline** (Design → Implement → Independent Review) | Prevents parallel workers from inventing incompatible types or traits |
| 2+ independent failure classes or disjoint crate/module slices | **Parallel writers in isolated worktrees** (`--write-scope` + `--no-update-baseline`) | Keeps diffs clean and mechanically bounded before coordinator merge |
| Public API, serialization, concurrency, `unsafe`/FFI, deep refactor, or release | **Implementer + clean-context adversarial reviewer** | Eliminates confirmation bias before handoff |

## Architecture before implementation (but not over-specification)

For substantial work, an architect agent or planning pass must capture: invariants, constraints, hot path budgets, alternative designs and how to prove results. Ask pointed questions of the proposal: Who owns mutable state? Which borrows overlap? What allocates per request/tick? Can queues grow? Where can execution panic? What is measured? Which observable order must be preserved?

Give the implementation agent goals and non-negotiables, but leave room to choose a different architecture with a documented rationale. Don't force ECS, generic `traits`, three crates, or a ban on `Arc` when requirements do not justify them. When a crate extraction is proposed, the architect must compare the four layout options in `references/crate-boundaries.md` and produce `templates/crate-decision.md` with paths, dependency direction, costs and an explicit KEEP/LIB-BIN/WORKSPACE/INDEPENDENT/DEFER recommendation. The auditor independently challenges the evidence for a split.

## Quality-driven refactoring (sub-modes)

Before accepting "clean up Rust" or "make it professional," use `references/refactoring.md` to turn vague quality concerns into specific contracts, risks and testable outcomes. Run `rust-guardrails report` only as an evidence index: its plan ranks places to inspect, it does not decide what to change. The architect selects a small high-confidence improvement, the implementer first characterizes behavior and applies a bounded change, and the auditor checks whether it actually improved the intended quality dimension without increasing complexity elsewhere. Choose `audit`, `refactor` or `deep-refactor` based on evidence; do not silently upgrade scope. A single cohesive crate is often preferable to a gratuitous workspace.

## Work partitioning and suggested roles

- **Coordinator**: owns the plan, freezes shared contracts/`Cargo.toml` changes on the base branch before fanning out writers, verifies delegated P0/P1 audit findings against code, merges slices in order, and runs the single integrated `gate`.
- **Architect**: compare alternatives and produce a short, falsifiable design. For quality debt, classify confirmed vs suspected findings, define refactor scope and use `templates/refactor-plan.md`. Complexity should be earned.
- **Implementer**: make coherent changes within its declared write scope, preserve tests, record evidence. Refuse a superficial borrow-checker workaround without examining alternatives.
- **Auditor / Adversarial Reviewer**: separate context/agent from implementer; actively seek counterexamples and hidden state, allocations, concurrency and nondeterminism.
- **Performance reviewer**: verify workload and numbers rather than repeating claimed speedups. Can be combined with auditor on small tasks.

Partition rules:

- When many failures need fixing, split by **kind of failure** (one distinct difference or error class per agent) or by **disjoint crate/module boundary**, never two writers on the same root cause or shared manifest (`Cargo.toml`, `Cargo.lock`, workspace root `lib.rs`).
- Freeze any shared type, trait, or error enum change on the base commit first; only then spawn parallel writers against that base.
- Check `rust-guardrails rules .` (`rust/RULES.md`) and known bugs before opening a new fix so repeats route to the established rule.
- Size concurrent builds to the host's RAM/CPU budget (use `scripts/run-guardrails.sh` / `--low-memory` / `--jobs N`).

## Worker brief contract

Give every delegated subagent the same six ordered fields (see [subagents](subagents.md) for role kits, `BLOCKED` escalation, resume-vs-respawn rules, and opt-in [templates/subagents/](../templates/subagents/README.md)) so workers stay inside scope and return compact, verifiable results:

```text
Mode/Profile: <audit|implement|refactor> / <service|engine|library|ffi|prototype>
Objective:    <1-2 sentences: observable outcome and the oracle>
Write scope:  READ-ONLY | <exact globs, e.g. crates/foo/src/** and crates/foo/tests/**>
Base & Rules: <base commit SHA/ref>; relevant rust/RULES.md items; what NOT to touch
Verify:       <exact command; writers pass repeatable --write-scope <glob> flags (e.g. --write-scope crates/foo/src/** --write-scope crates/foo/tests/**) --base <ref> --no-update-baseline>
Return:       five-line deliverable (Scope, Change, Checks, Perf, Risks) + exact file:line evidence
```

- Read-only workers edit nothing and leave no scratch files in the repository.
- Writer workers run `gate` with `--write-scope` and `--no-update-baseline` so parallel branches never conflict on `.rust-guardrails/gate-baseline.json`.
- Workers never paste raw `--format json`, `markdown`, or `guardrails` dumps into their reply to the coordinator.

## Coordinator integration and stall protocol

1. **Verify delegated leads**: after a read-only audit fan-out, inspect the actual code for every reported blocker/high finding before adopting or escalating it.
2. **Integrate in dependency order**: land shared types/interfaces first, then merge independent worker branches one by one, checking for cross-boundary drift (duplicated helpers, mismatched error types, inconsistent feature flags).
3. **Run one integrated `gate`**: once all slices are merged into the coordinator's working tree, run `rust-guardrails gate .` **without** `--no-update-baseline` so workspace-wide compilation, tests, cross-tool checks (`port-overlap`, `fast-anything-sync` at repo root), and the single `.rust-guardrails/gate-baseline.json` ratchet update happen cleanly.
4. **Stop on `stalled:`**: if `gate` prints `stalled:` (3 consecutive changes without lowering failing items), stop delegating retry loops and present the failing checks and options to the user.

## Use what the harness offers

Use a row only when the harness has that tool; the skill works without any of them.

| Tool | Use it for |
| --- | --- |
| Language server (rust-analyzer) | Callers, implementations and types before changing a signature, instead of a text search. Its diagnostics guide the edit; they do not replace `gate`. |
| Background commands | A `gate` or build that takes minutes. Do not edit Rust files while it runs, since its result covers the source it started from, and hand off only after reading that result. |
| Subagents | Read-only multi-crate audit fan-out, parallel disjoint writers, or clean-context adversarial review. Use the role kits and `BLOCKED`/resume lifecycle in [subagents](subagents.md) (or opt-in [templates/subagents/](../templates/subagents/README.md)); always pass the 6-field brief, and for review pass base rev, diff, and oracle—not your conclusions. |
| Isolated worktrees | Two or more agents that write at the same time. Each worktree has its own `target/`, so count the disk, pass `--no-update-baseline` inside workers, and on tight RAM (`--low-memory`, which implies `--jobs 1`) serialize `gate` runs one at a time or let workers run scoped `cargo check`/tests while the coordinator gates sequentially. |
| Stop hook (Claude Code) | Asking for `gate` when Rust changed since its last pass. The user opts in: [INSTALL](../INSTALL.md#optional-claude-code-stop-hook). |

## Context capsule and compaction recovery

During long or multi-agent sessions, keep a compact 5-line state capsule in your working notes (updated when workers start, merge, or finish):

```text
Goal/Oracle:  <what defines done + oracle>
Base rev:     <SHA/ref>
Workers:      <name -> worktree/branch -> write-scope -> status>
Decisions:    <closed design choices + rules added to rust/RULES.md>
Next gate:    <pending verification or merge step>
```

After the context is compacted, reread `SKILL.md`, `rust-guardrails rules .`, and the state capsule before the next edit or worker dispatch.

## Trigger / refresh sequence

Read `SKILL.md` at the start of a Rust change; re-load the relevant reference when: a borrow checker error leads to a new clone/take/interior-mutability choice; an allocation enters a known hot loop; concurrency topology changes; porting a state machine; a benchmark is used to support a claim; or reviewers return findings. At handoff, re-run the checklist rather than relying on the skill being buried in a long context.

## Independent review prompt

Pass only the base revision, the diff, the oracle, and the actual checks run—omit the implementer's rationale or conclusions.

```text
You are an adversarial Rust reviewer, independent of the implementation agent.
Inspect the diff and affected call paths. Search for architectural borrow-checker
appeasement, deep clones/allocations in measured hot paths, temporary invalid
state from mem::take, unbounded tasks/threads/queues, unsafe/FFI assumptions,
semantic drift, unjustified crate boundaries, opportunistic reworks, API breakage and false performance claims. For every concern give:
file:line, reachable trigger, mechanism, impact, evidence, severity, introduced /
pre-existing / unknown attribution, disposition, and a concrete alternative.
Distinguish verified problems from hypotheses. Do not assume any API is bad
merely because it is clone/Arc/RefCell/trait/ECS. Identify missing tests.
Return GO / GO WITH RISKS / NO-GO and the exact checks that ran.
```

## Reviewer feedback handling

Triage findings by evidence, not volume. Resolve blockers first; implement corrections; add regression tests; ask an independent agent or fresh pass to verify fixes. Record corrected/verified, legitimate use, accepted in-scope limit, or investigation pending with evidence and unresolved question. Keep pre-existing debt separate from introduced regressions; neither a severe label nor an untouched file establishes impact or authorizes unrelated repair. Compare first and current solutions when fixes accumulate state, caches, tasks or abstractions; retain each addition only with a contract/lifecycle reason, and reconsider simplification. Do not let the implementer silently dismiss unresolved findings. Update project rules only with stable generalizable principles, not one-off incident logs: one sentence each, with `rust-guardrails rules . --add "<rule>"` (bullets in `rust/RULES.md`, shared with rust-anything). Read them before every change. Repeated rules that a lint or test can enforce belong in `clippy.toml` (`disallowed-methods`, `disallowed-types`) or a test, where they apply without being read.

## Cargo / filesystem hygiene in multi-agent workflows

A Reddit commenter described many duplicate workspaces and large disk-write volume from unmanaged agent runs; treat the report as an anecdote, not typical behavior. In parallel-agent setups:

- Reuse a tracked workspace and coherent Cargo target-cache strategy; avoid creating repeated duplicate package trees and installing the same dependencies per agent.
- Do **not** run `cargo clean`, delete `target/`, or replace lockfiles as a casual workaround. Obtain permission for disruptive cleanup.
- Avoid simultaneous cargo commands that contend on the same `target` lock when they provide no speed benefit. Consider isolating targets only when contention actually justifies the disk cost.
- Keep `.rust-guardrails/gate-baseline.json` owned by the coordinator: parallel worktree workers pass `--no-update-baseline` so baseline updates never collide on merge.
- When `rust-anything` and `fast-anything` coexist in a repository, workers may gate inside their port crate, but the coordinator must run `rust-guardrails gate .` at the repository root so `port-overlap` and `fast-anything-sync` execute.
- Measure incremental `cargo check` and disk consumption when turnaround time is a constraint. Keep build artifacts and skill docs out of the agent context unless needed.

## Standard deliverable

Output tokens are the most expensive ones, so the default handoff is five lines:

```text
Scope:   <mode>: what changed and why; files touched
Change:  behavior added or preserved; contracts touched, or "none"
Checks:  each command or `gate` check: PASS | FAIL | UNVERIFIED (reason) | N/A (reason)
Perf:    measured before -> after on <workload>, or UNMEASURED
Risks:   open risks, unverified paths, rollback; or "none known"
```

`rust-guardrails gate` prints the check lines; quote its failing lines instead of retelling them.

### Full record

Use it for **deep-refactor**, and for any change that touches a public API, serialization, unsafe/FFI, concurrency or a release, or when the user asks. Fill only the applicable slots; they do not change auditor output formats. Reuse linked evidence rather than repeating it.

- **Mode/scope:** intent/invariants; base/candidate revisions, dirty diff identity and compared range; observed inventory/exclusions versus inferred execution paths.
- **Architecture decision + alternative:** include crate ADR when relevant. First solution → current revisions: added/removed state, dependencies, abstractions and lifecycle rules, motivating review findings and why retained; compare simplification/local/structural options. Name the starting proposal if no prior revision exists.

| Existing/new file | Why changed | Behavior/contract before → after | Affected consumer/path | Verification evidence or gap |
| --- | --- | --- | --- | --- |
| | | | | |

- **State/resources:** new/changed state → owner/mutator → invalidation/reset/cancel/join/drop, necessity and failure/shutdown behavior, or justified N/A. Include effects of changed `Arc`, locks, caches and tasks without treating the syntax as a defect.
- **Regression surface:** affected scenarios and denominator if known, inferred versus exercised paths; bug case failing before/passing after with both identities/evidence or unavailable/unsafe reason and limit. Characterization/new-feature checks state their different objective. Supported feature-off/cfg/other target behavior: evidence, intentional authorized change, or UNVERIFIED.
- **Ownership/allocations/concurrency:** reachable runtime/blocking context, locks/await, pool admission/saturation and cancellation; for changed logs, activation/frequency/sink and observed or unknown cost. See [concurrency](concurrency.md) and [async reliability](async-reliability.md).
- **Validation:** fill the [verification matrix](verification.md#verification-matrix), including counts, evidence freshness and each required outstanding check. Recommendations from the auditor remain not_run until executed.
- **Distribution, when applicable:** effective dependency versions/git/path/[patch] sources and reasons; toolchain/features/target/profile, built/linked/loaded artifact identities and actual consumer, connecting test/release evidence or marking gaps UNVERIFIED. See [supply chain](../policies/security-supply-chain.md) and [FFI](ffi.md); otherwise justified N/A.
- **Baseline/final measured metrics:** representative workload/environment and results, or UNMEASURED.

| Finding/path | Trigger and consequence | Severity/confidence | Attribution (introduced / pre-existing / unknown) | Evidence | Disposition and reason |
| --- | --- | --- | --- | --- | --- |
| | | | | | |

- **Review/remaining risks:** reviewer/source and candidate reviewed, actual checks, unresolved required checks, accepted limits and rollback. Identify self-review/documentary evaluation as such; review count does not prove closure.
