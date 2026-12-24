
# Rust Engineering Guardrails

*Correctness by construction.*

## Philosophy

**Guardrails prevent engineering mistakes; they do not impose architecture.**

**Correctness over compliance. Evidence over assumptions. Simplicity over ceremony.**

Safe Rust's guarantees depend on sound unsafe boundaries and libraries. Successful compilation does not establish correct behavior, architectural fit, predictable performance or maintainability.

1. **Correctness before compliance.** Compiler checks, Clippy and audits are useful gates, not proof of engineering quality.
2. **Architecture must be earned.** Modules, crates, traits, generics, typestate and arenas require benefits that justify their cost in this project.
3. **Ownership is a design tool.** Reconsider ownership when the borrow checker exposes friction; clones, locks and interior mutability need a purpose beyond silencing errors.
4. **Performance requires evidence.** Measure representative workloads. Fewer allocations, less code and zero-copy patterns do not automatically improve performance.
5. **Refactor for a reason.** Preserve observable behavior, identify concrete debt, compare alternatives and make the smallest coherent, verifiable change.
6. **Safety is non-negotiable; style is contextual.** Establish unsafe invariants and verification. Respect project context for names, module layout, crate count and implementation patterns.
7. **Agents must prove their work.** Report what was inspected, tested, measured, skipped and unresolved. Keep unverified assumptions visible.

The goal is the simplest Rust that is correct, safe, maintainable and demonstrably fit for its purpose.

Use for Rust implementation, review, quality-driven refactoring, code ports, async services, simulations, FFI boundaries, and performance work. The objective is **correctness + architectural fit + measurable efficiency + maintainability**, not merely making `cargo check` pass.

## Implementation quality

For requested implementation, inspect existing code, callers and tests; reuse project facilities before adding code, layers or dependencies. Define inputs, invalid states, errors, ownership and resource limits, then write idiomatic, readable code. Verify relevant success/failure paths and simplify the complete change without weakening contracts, safety or useful tests. Correctness and clarity take precedence over brevity.

Prefer straightforward ownership; justify traits, crates and clones by their actual purpose rather than banning them. Use installed Ponytail when available and relevant; otherwise apply the local simplicity policy. Ponytail Review is an optional second pass. Neither is a dependency or permission to change scope.

Read [implementation quality](references/implementation-quality.md) when implementing or choosing a new abstraction. Scale the effort to risk; a small fix needs no additional ceremony.

## 0. Activation and mode

1. Select the task mode: [audit](modes/audit.md) (inspect and report), [implement](modes/implement.md) (requested behavior), [refactor](modes/refactor.md) (scoped behavior-preserving improvement), or [deep-refactor](modes/deep-refactor.md) (justified architectural migration). Read the selected mode; modes describe authorized work, not CLI subcommands.
2. Select the domain [profile](profiles/README.md): **service**, **engine**, **library**, **ffi** or **prototype**. Profiles set emphasis independently of task mode. Inspect `Cargo.toml`, crate boundaries, dependencies/features, toolchain, tests, project rules and `.rust-rails.toml` when present; use [project profile policy](policies/project-profile.md). Don't assume a three-crate workspace, ECS, zero allocation, or `no_std` is appropriate.
   Establish the actual [source scope](policies/source-scope.md) before interpreting counts: the auditor uses Git selection when available, includes maintained untracked sources, and reports filesystem fallback. Without a root manifest it discovers nested Cargo projects from the same source inventory; keep independent crates independent. Use `--include-ignored` only when that broader scope is intended.
3. Read the *one* reference the task needs, from the [index in SKILL.md](SKILL.md#references); load more only when evidence warrants it.
4. For nontrivial tasks, establish a *before* baseline or state explicitly why no baseline is possible. Identify invariants and user-visible behavior before editing.

## 1. Non-negotiable engineering behavior

- **Borrow checker as design feedback.** Before adding `.clone()`, `.collect()`, `Rc<RefCell<_>>`, `Arc<Mutex<_>>` or `mem::take` *solely to compile*, examine smaller borrows, split state, helper functions receiving only needed fields, ownership transfer, IDs/arenas, and message passing. A clone may still be correct—explain its size, frequency, and purpose.
- **No unexamined hot-path allocation.** Identify hot paths via application knowledge and profiling; inspect allocation candidates there. No blanket ban on `Vec`, `collect`, clone, or hashmap in non-hot code. Preferring reusable scratch space is conditional on evidence and complexity.
- **Avoid accidental hidden state.** An extracted field via `mem::take` is replaced with `Default` during downstream calls; check nested access, reentrancy, early return, and panic/unwind invariants. `mem::take` is not inherently bad.
- **Avoid God objects and mechanical OOP ports.** Select decomposition by responsibility, not by arbitrary file-length targets. Use `newtype` identifiers, explicit state transitions, appropriate `traits`, and well-scoped modules where they pay for themselves.
- **Refactoring must address concrete quality debt.** Do not equate fewer lines, new abstractions, additional crates or disappearance of `clone` with improvement. For a refactor, preserve the observed contract, characterize untested behavior first, prioritize by demonstrated risk/benefit, and stage small reversible changes. Follow `references/refactoring.md` and `templates/refactor-plan.md`; no repo-wide rewriting by default.
- **Crate boundaries must be earned.** Do not split on LOC thresholds, force a fixed number of crates, or assume a workspace is faster. Before any crate extraction, use `references/crate-boundaries.md` to compare **single crate/modules → lib+bin → workspace → independent crates**. Record an ADR and the evidence: cohesion, coupling, public API, dependency DAG, ownership, test isolation, feature resolution, measured build cost and migration risk. If the benefit is not established, keep modules or defer.
- **Make invalid states hard, not APIs unusable.** Consider validated newtypes, typestate, runtime enums and generational keys where the domain benefits; verify runtime deserialization and long-lived ID behavior. Check arithmetic overflow, rounding, ordering and serialization parity before changes. See `references/type-safety.md`.
- **Concurrency is budgeted.** No unbounded thread/task creation, buffers, queues, or accidental blocking within async runtimes. Investigate data ownership and channels before shared mutable state where sensible. `Arc` itself is a legitimate tool, not an error. Analyze cancellation-safety, overload policy, bounded capacity and shutdown behavior; see `references/async-reliability.md`.
- **Safety matters.** Do not introduce `unsafe` to bypass compiler errors. If FFI or a demonstrated need requires unsafe, document invariants, isolate it behind a safe API, and review separately. Never weaken tests or lints to force a pass.
- **Correctness is a gate.** Preserve specified results, observable ordering, error behavior, and compatibility. For deterministic systems, test replay parity; for FFI, test ABI and lifetime contracts.
- **Content fit is a rendering contract.** For native UI, derive layout and effective window requirements from the same content geometry. Preserve requested bounds, font policy and deliberate canvas semantics. Verify the actual renderer/variant; a compile or a screenshot of another variant does not prove visual correctness. See `references/native-layout.md`.
- **Performance claims require evidence.** Record before/after, workload, release profile, machine/environment, repeated runs, variance, and caveats. Do not claim an improvement based on fewer `.clone()` tokens or prettier code.

### Version-aware crate and toolchain work

Before using a crate API, cleaning/refactoring its callers, or updating a dependency, verify the exact version/source resolved for the affected workspace member, target and feature selection. Compare `Cargo.lock` with available dependency metadata (for example `cargo metadata --frozen`), installed source, git revisions, path dependencies and `[patch]` overrides. A `Cargo.toml` range or lockfile entry alone does not establish which duplicate version or features the target uses. Check the active toolchain, `rust-toolchain.toml` when present, edition and MSRV requirements. If resolution/source is unavailable or inconsistent, mark it **UNVERIFIED**; do not run `cargo update` or install a toolchain merely to inspect.

Consult official crate documentation for the resolved version **before changing crate-dependent code**, including feature/target gates, behavior and deprecations. Use the matching version on docs.rs or the project's versioned docs; for standard-library APIs, check documentation and stabilization against the project's actual Rust toolchain. If versioned docs are unavailable, use matching release/tag documentation, changelogs, source and tests. Latest docs and pinned skill examples are not evidence that an API exists under the project's version/features.

For an update, establish **current and intended target versions**, consult their documentation and intervening migration/release notes, and assess MSRV, edition/toolchain requirements, default/optional features, transitive dependencies, target/`no_std` support and native/FFI compatibility as applicable. Update only when requested or justified within the authorized task. Cleanup does not authorize a crate/toolchain upgrade; a newer release alone is not a reason to change either.

Inspect manifest/lockfile changes, keep unrelated dependencies unchanged, and run affected check/test/Clippy and consumer checks for the relevant feature/target/MSRV combinations. Preserve API, serialization and error contracts or identify intentional migration changes and rollback. Report versions/revisions, documentation URLs or local paths, update rationale and actual checks. Reuse verified evidence while dependency resolution, features, target and task assumptions remain unchanged.

## 2. Workflow (required when changing Rust)

**Inspect → Design → Implement → Verify → Review**. Scale the depth to risk; audit stops at findings and recommendations. When refactoring, use the six-phase quality process and autonomous scope limits in `references/refactoring.md`.

**A. Investigate**: inspect existing code and test coverage; locate allocations/locks/ownership conflicts; identify which code is truly hot. Apply **Version-aware crate and toolchain work** before crate usage, cleanup or upgrades. Optionally run the read-only auditor: `rust-guardrails report . --format agent` lists what each analyzer checked or skipped and the findings grouped by rule and file. The [README](README.md) documents its layers (`--with clippy` and `--with llvm-lines` build the project: trusted code only), debt baselines, benchmark comparison and `gate`.

A finding is an investigation lead, never proof: the AST engine has no type information, and a `SAFETY:` label never proves soundness. Before acting on one, read the code at its location and pick keep / minimal / structural. Record one disposition with evidence: fixed and verified, legitimate use retained, or investigation deferred with the unresolved question. Valid code need not change or acquire comments to silence a signal. Report recommendations are **not_run**, never results, and a debt baseline is reviewed before it is accepted, never regenerated to pass CI ([continuous refactoring](policies/continuous-refactoring.md)).

**B. Design**: for substantive changes, compare at least two options, including a minimal correction. For existing debt, compare keep-as-is / minimal fix / structural alternative using evidence; do not perform an opportunistic repo-wide rewrite. State trade-offs in readability, ownership, allocations, latency, compile time, API and invariants. Don't cargo-cult the Reddit case study. If a plan asks for a user-facing mock/preview, build it in the owning stack (real Rust for Rust-owned surfaces, never Rust for non-Rust or other-language components such as Flutter), present real rendered screenshots/output in chat or plan Markdown (default; launch/open a live interactive preview only when the user or a project rule explicitly asks for one, never handing manual run commands), keep it isolated, and stop/delete temporary mock code yourself once approved/replaced unless the user explicitly asks to keep it ([planning mocks](references/implementation-quality.md#planning-mocks-and-temporary-prototypes)). **If proposing additional crates**, analyze all four layout options via `references/crate-boundaries.md`, record `templates/crate-decision.md`, and default to the least complex design that meets observed needs. Never silently add crates during an unrelated refactor.

**C. Implement**: make the smallest coherent architectural change; for risky legacy paths, write characterization tests first and keep mechanical moves separate from behavior-changing optimizations; avoid repeated token-level borrow-checker appeasement. Keep public APIs stable unless deliberately changed. Make behavior easy to test without I/O where appropriate (Sans-IO). For justified crate splits, first establish internal module boundaries and separate pure code movement from behavioral changes. Record the [change surface and revision evolution](references/agent-workflow.md#standard-deliverable): each file's purpose, contract/consumer, new state owner and closure, and why additions since the first solution remain necessary. Evaluate `Arc`, locks, caches and tasks by their effects; no token-count or LOC gate.

**D. Verify**: select techniques using [verification intelligence](references/verification-intelligence.md), then run applicable checks from `references/verification.md`. A recommendation is not execution; missing tools, unsupported targets and skipped cases remain unverified. Attribute each result using the [verification matrix](references/verification.md#verification-matrix): package, test kind, valid features/cfg, target/runtime, profile and artifact, command/job, actual counts and candidate freshness. Exit zero with zero/all-skipped tests or stale evidence leaves behavior **UNVERIFIED**; preserve runner failures as **FAIL**. A refactor must verify observable behavior, API/error/serialization contracts and relevant feature/target combinations, including supported feature-off paths. For perf-sensitive changes, measure release-mode representative workloads. If unavailable, mark results **UNMEASURED**. On migration, require golden outputs / differential comparisons from `references/parity.md`. For crate moves, validate relevant feature/target combinations, dependency directions, exposed API and comparable cold/incremental build timings **only if performance is claimed**.

**E. Review**: request independent reviewer in a fresh context when available; otherwise do a deliberate skeptical pass. The reviewer must examine architectural debt, concurrency assumptions, false speed claims, tests, and compatibility, not just `cargo clippy`. Re-read this skill at handoff/review in long agent sessions.

## 3. Severity and decision policy

Establish defect severity from the actual operation and its callers. A missing `SAFETY:` comment or `# Safety` section is medium documentation review, not proof of unsoundness. How the auditor itself classifies findings is in the [README](README.md#auditor-severity).

- **BLOCKER**: failing correctness tests, unsafe soundness risk, violated deterministic/ABI contract, known deadlock, lost state, or proven unacceptable regression.
- **HIGH**: unbounded resource growth, verified harmful hot-path allocations, panic-sensitive temporary invalid state, concurrency oversubscription, unreviewed FFI.
- **MEDIUM**: plausible but unmeasured hotspot, God-object trend, excessive coupled borrows, unnecessary work with evidence incomplete.
- **INFO**: style issue, isolated justified clone, optional performance idea.

A refactor with unverified changes to public behavior, serialization, state invariants or critical error handling is a **BLOCKER**, not merely maintainability work. A crate split without demonstrated benefit is **not automatically a blocker**; it is an architecture-review question. A new dependency cycle, broken public API or lost runtime invariant can become a blocker based on evidence.

Never escalate `clone`, `Arc`, `mem::take`, raw line count, or a single `impl` count to BLOCKER solely from a regex match. No universal numeric thresholds: project-specific budgets belong in repo docs/CI.

## 4. Required handoff format

By default hand off in the [five lines of the standard deliverable](references/agent-workflow.md#standard-deliverable): scope, change, checks, performance, risks. Use **PASS**, **FAIL**, **UNVERIFIED** or **N/A** with a reason per check; performance without measurement is **UNMEASURED**; never claim a check that did not run. An unchanged signature does not establish unchanged semantics, encoding or generated bindings.

For **deep-refactor**, and for changes to public API, serialization, unsafe/FFI, concurrency or a release, use the [full record](references/agent-workflow.md#full-record) and the [decision record](templates/refactor-plan.md): file-level change surface, the option chosen and the alternative rejected (crate boundaries: **KEEP / LIB-BIN / WORKSPACE / INDEPENDENT / DEFER** with ADR), hot-path and concurrency evidence, and review findings with introduced / pre-existing / unknown attribution. A reviewer's severity label or repeated reviews do not establish a defect or close verification gaps.

## 5. Templates and examples

The references are indexed in [SKILL.md](SKILL.md#references). A quality-driven refactor records `templates/refactor-plan.md`; the report's plan items map onto its findings, options and slices. A crate or workspace proposal fills `templates/crate-decision.md` before any package is added; the report's metadata section and the raw `topology` JSON are inputs to that decision and never decide architecture. Example ownership split: `examples/split_state.rs`; differential test with known differences: `examples/differential-parity/`. Check the other templates only if the user asks to add repository-wide rules or CI.
