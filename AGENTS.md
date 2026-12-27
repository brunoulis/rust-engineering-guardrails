# Maintaining Rust Engineering Guardrails

This file governs contributions to **this skill and its auditor**. `SKILL.md`
governs Rust engineering in consuming projects. Do not copy maintainer commands,
our MSRV, or repository policies into those projects. Installing the skill does
not automatically install these instructions into a consumer's root.

## Start with the affected responsibility

Read `git status --short --branch`, the relevant diff, `README.md` and
`CONTRIBUTING.md`. Read `SKILL.md` to understand the consumer contract, then only
the reference and implementation needed for the task. Do not load all references.
For tool changes also read [the tool instructions](tools/rust-guardrails/AGENTS.md).
Read [docs/pitfalls.md](docs/pitfalls.md): mistakes already made here, each with its rule
(Claude Code loads it through `CLAUDE.md`). Add one in the same change whenever a mistake is
worth not repeating.
Ownership below means **component responsibility**, not an invented person or team.

| Change | Responsible source | Follow-on consumers and verification |
| --- | --- | --- |
| Activation, engineering workflow, compatibility | `SKILL.md`; `modes/` | `README.md`, `INSTALL.md`, relevant reference; scenario/link review |
| Companion skills | `skills/*/` | `install.sh`, `install.ps1`, `.github/scripts/verify-repo.py`, `SKILL.md`, `README.md`, `INSTALL.md` |
| Domain emphasis | `profiles/README.md`; `policies/` | Tool profile model and scan adjustments if executable behavior changes; default/core tests |
| Ownership, async, refactoring or performance guidance | `references/` | Relevant `modes/` and `templates/`; exercise a concrete usage scenario |
| New detector or false positive | `tools/rust-guardrails/src/scan/`; `src/rules.rs` within that tool | Registry/playbook, model and source scope; unit regressions plus `tests/ast_precision.rs` or `tests/cli.rs` |
| File selection or nested Cargo discovery | Tool `src/scope.rs`, `src/discovery.rs`, `src/scan/mod.rs` | Source and analyzer inventory; `tests/scope.rs`, `tests/discovery.rs`, `tests/ast_precision.rs` |
| Config, debt baseline or exceptions | Tool `src/config.rs`, `src/baseline.rs`; `templates/rust-rails.toml` | `policies/project-profile.md`, `policies/continuous-refactoring.md`; `tests/config.rs`, `tests/baseline.rs` |
| CLI, report or gate | Tool `src/cli.rs`, `src/main.rs`, `src/report.rs`, `src/gate.rs`, `src/project_rules.rs`, `src/sarif.rs`, `src/legacy.rs` | All format consumers, exit policy and fixtures; `tests/cli.rs`, `tests/gate.rs`, `tests/guardrails.rs` |
| Claude Code Stop hook | Tool `src/stop_hook.rs`; last-run record in `src/gate/mod.rs` | `INSTALL.md`; `tests/stop_hook.rs`. Never build, never exit 2, never ask twice about one source state |
| Imported security evidence or verification recommendations | Tool `src/security.rs`, `src/verification.rs` | `policies/security-supply-chain.md`, `references/verification-intelligence.md`; `tests/security_verification.rs` |
| Shared family export | `contracts/`; tool `src/report.rs` | Five sibling exporters; `tests/guardrails.rs`; schema/version review |
| Executable ownership/concurrency/FFI examples | `examples/` | Matching README, independent oracle and relevant CI job; commands below |
| Build, feature or dependency change | Tool `Cargo.toml`, `Cargo.lock`, `rustfmt.toml`; `.github/workflows/skill-ci.yml` | MSRV, both engines, opt-in integrations, all affected examples/platforms |
| Installation or host routing | `INSTALL.md`, `templates/always-on-agent-rule.md`, `templates/AGENTS.snippet.md` | Consumer discovery separately from file placement; preserve local customizations |

Paths described as tool `src/` or `tests/` are relative to
`tools/rust-guardrails/`. For example, fix test-only cfg selection in
`src/scan/ast.rs`/`src/scan/mod.rs`, then add a production counterexample in
`tests/ast_precision.rs`; do not globally lower severity to hide the false positive.

## Architecture and compatibility

- `SKILL.md` is the consumer entry point. `modes/` supplies audit, implement,
  refactor and deep-refactor procedures; `references/` supplies conditional depth.
  `policies/`, `profiles/` and `templates/` carry specific contracts and examples.
- `tools/rust-guardrails/` is an independent Rust binary crate, not a root Cargo
  workspace. `src/main.rs` orchestrates CLI/config, selected source inventory,
  analyzers, findings, baseline comparison, report rendering and exit decisions.
- The default `ast` feature uses optional `syn` and `proc-macro2`. The
  `--no-default-features` core has no third-party dependencies. Preserve both.
  AST analysis is syntactic: it does not resolve receiver types or expand macros.
- The auditor declares edition 2021 and `rust-version = "1.96"`; CI validates
  Rust 1.96.0. Check resolved versions/features/target before crate API changes.
  Neither this MSRV nor the example dependencies set consumer requirements.
- Skill version in `SKILL.md`/`README.md` and auditor package version in Cargo
  are separate (currently 1.7.0 and 1.5.0). Update each only for its own change;
  a documentation correction does not justify an unrelated version/dependency bump.
- Preserve native rule IDs, confidence/severity meaning, path/line attribution,
  source selection, CLI defaults, config precedence, exception expiry, baseline
  identity/counts, report schema 2, legacy schema 1, SARIF 2.1.0 and exit behavior.
  Config schema 1 accepts the documented strict TOML subset, not arbitrary TOML.
- `contracts/guardrails-report.schema.json` is the optional family export schema.
  Its canonical source is the C++ sibling; coordinate semantic/version changes
  across all five copies and exporters. Keep original evidence classifications.
- Sources, manifests and tests are maintained inputs. Cargo owns generated
  `target/` outputs and lockfile resolution; inspect intentional lockfile updates.
  Do not hand-edit binaries/build outputs or regenerate baseline/expected reports
  to obtain green gates. Keep synthetic fixture provenance and tracked fixtures.

## Working procedure

Use **DISCOVER → UNDERSTAND → PLAN → IMPLEMENT → VERIFY → REVIEW → HANDOFF**.
Scale effort to risk: a prose correction needs a focused diff/link review;
a parser, public output or shared-state change needs behavioral evidence.

1. **DISCOVER:** inspect dirty/staged/untracked work and relevant history; search
   existing implementation, callers and tests before introducing code or helpers.
2. **UNDERSTAND:** trace input → scope → finding → report/gate consumers. Record
   current errors, side effects, ordering, ownership and feature/target assumptions.
3. **PLAN:** choose the smallest complete change and its verification. For a real
   architecture decision compare keep/minimal/structural options; consult
   `references/crate-boundaries.md` before splitting crates or adding dependencies.
4. **IMPLEMENT:** preserve responsibilities and unrelated edits. Characterize
   risky behavior first; keep mechanical moves separate from intentional changes.
5. **VERIFY:** run relevant commands below. A detector needs a reproduced bad case
   and legitimate counterexample, with the regression failing before the fix.
   Preserve raw pre/post results; correct a flawed test separately and explain it.
6. **REVIEW:** inspect the complete diff, including deleted logic and new/untracked
   files. Map removed behavior to consumers and evidence: preserved, intentionally
   removed within scope, or unresolved. Review both feature paths and output users.
7. **HANDOFF:** state what/why, contracts preserved or deliberately migrated,
   commands/results, measured performance or no measurement, limitations and
   residual risks. Give next steps only for genuine unfinished work.

The four **skill modes** are not four auditor CLI subcommands. `audit` means
read-only investigation and findings; `implement` introduces requested behavior;
`refactor` preserves observable contracts; `deep-refactor` requires justified
alternatives, staged parity checks and rollback within the authorized scope.
The tool's legacy `audit` command is a particular output interface, not that entire
skill workflow. Never turn an audit request into automatic source rewrites.

## Engineering decisions and integrity

- Reuse existing functions and standard-library facilities. Justify new traits,
  crates, wrappers or configuration by a current use case; avoid one-call layers,
  duplicated constants and broad stylistic rewrites. Readability wins over terse
  expressions. Comments explain invariants or decisions, not obvious syntax.
- Verify an API against the resolved crate version, features, target and MSRV;
  use matching official docs/source. Do not invent APIs, silently swallow errors,
  manufacture defaults for invalid input or add defensive code that hides failure.
- Treat `clone`, `Arc`, `Mutex`, iterators and allocations contextually. Inspect
  borrowing/lifetimes, `Send`/`Sync`, cancellation, bounded queues, shutdown and
  panic/error paths. Document required unsafe invariants at the safe boundary;
  a `SAFETY:` marker or passing tests alone does not establish soundness.
- Before shared/API refactors identify all callers, outputs, errors, ordering,
  serialization, effects and resource ownership. Preserve them with relevant
  regression/consumer checks. An intentional contract change needs explicit scope,
  migration/version implications and rollback; do not disguise it as cleanup.
- For performance, identify an actual CPU, allocation/RSS, I/O, lock or concurrency
  bottleneck. Compare the same workload, toolchain, features, target and release
  profile before/after with repeated samples and uncertainty. Report memory
  domain and maintainability costs. Static matches and llvm-lines IR counts are
  not runtime speed measurements. Without comparable measurements make no speed claim.
- The auditor never edits target sources or `Cargo.lock`. Explicit report/baseline
  output paths do write artifacts. Default metadata is frozen; opt-in Clippy and
  llvm-lines build targets and execute their build scripts/proc-macros. Do not
  silently enable them on untrusted projects; describe effects and trust needs.
- Preserve others' staged, unstaged and untracked work. Do not reset, overwrite,
  clean, force-push or recursively delete it. Resolve overlapping edits with the
  user when the desired outcome cannot be inferred. Keep unrelated debt separate.
- Do not print secrets, edit credentials, alter production settings or add arbitrary
  dependencies. Do not bypass security gates, blanket-suppress lints, weaken tests
  or renew exceptions to force success. A static audit is not a security certificate.
- Follow `CONTRIBUTING.md` for Git/PR evidence and the user's requested delivery;
  do not import another project's contribution restrictions. Commit, publish or
  modify installations only within the requested scope.

## Verification commands

Run these from the **repository root**. Cargo commands compile trusted local
tooling/fixtures and can populate `target/`; `--locked` prevents lockfile changes
but does not promise offline operation. Use `--offline` only when dependencies
are cached. Inspect `.github/workflows/skill-ci.yml` for the full current matrix.

| Command | Purpose and limits |
| --- | --- |
| `cargo build --manifest-path tools/rust-guardrails/Cargo.toml --locked` | Build default auditor; compilation alone is not behavior verification |
| `cargo fmt --manifest-path tools/rust-guardrails/Cargo.toml --all -- --check` | Check maintained Rust formatting without rewriting |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked` | Unit and CLI/fixture tests; ignored integrations remain unexecuted |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --no-default-features` | Dependency-free core; AST-only omissions must be reported |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked -- --ignored` | Execute opt-in build-backed integrations with default features |
| `cargo clippy --manifest-path tools/rust-guardrails/Cargo.toml --locked --all-targets -- -D warnings` | Default static checks; requires Clippy |
| `cargo clippy --manifest-path tools/rust-guardrails/Cargo.toml --locked --no-default-features --all-targets -- -D warnings` | Core static checks |
| `cargo run --manifest-path tools/rust-guardrails/Cargo.toml --locked -- --help` | Inspect actual CLI; no global installation required |
| `cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked` | Independent ownership and property contracts, separate dependencies |
| `cargo test --manifest-path examples/differential-parity/Cargo.toml --locked` | Differential test with `known-diffs.jsonl`: exact match, stale and changed known differences |
| `cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked --no-default-features --features loom --test loom` | Bounded Loom model, not general concurrency proof |
| `cargo run --manifest-path examples/verification-contracts/Cargo.toml --locked --release --no-default-features --bin allocations` | Allocation event example; not RSS or timing |
| `cargo +nightly-2026-06-01 miri test --manifest-path examples/verification-contracts/Cargo.toml --locked --no-default-features --test ownership` | Requires installed pinned nightly/Miri; no implicit installation |
| `cmake -S examples/ffi-contract -B examples/ffi-contract/build` | Configure actual C consumer; needs CMake, Rust and a C compiler |
| `cmake --build examples/ffi-contract/build --config Release` | Build independent native contract |
| `ctest --test-dir examples/ffi-contract/build -C Release --output-on-failure --no-tests=error` | Run C consumer; no sanitizer or invalid-pointer guarantee |
| `git diff --check` | Whitespace check for tracked diffs; inspect new files separately |

`CONTRIBUTING.md` contains executable `rustc` example checks. Example-specific
READMEs and CI contain formatting/Clippy details. CI covers Linux/macOS/Windows;
Loom and Miri have separate Ubuntu jobs. Configuration is not a hosted result.
`python .github/scripts/verify-repo.py` checks the `SKILL.md` frontmatter (only Agent
Skills fields, so every harness and claude.ai accept it), versions, local links and the
schema. No Markdown formatter is configured: review activation, relevant templates and
concrete usage scenarios; report external validation separately.

Use **PASS** (ran and passed), **FAIL** (ran and failed), **NOT RUN** (not executed),
**NOT AVAILABLE** (missing prerequisite), or **NOT VERIFIED** (insufficient evidence)
in the maintainer handoff, with scope, command, counts/skips, platform and artifact.
These labels do not change native report statuses or the consumer handoff contract.
Zero tests, all-skipped cases, stale artifacts or untested platforms cannot establish
behavior. Failed requested analyzers remain failures even with an accepted baseline.
