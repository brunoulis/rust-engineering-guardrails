<div align="center">

# Rust Engineering Guardrails

*Correctness by construction. Guardrails prevent engineering mistakes; they do not impose architecture.*

[![CI](https://github.com/brunoulis/rust-engineering-guardrails/actions/workflows/skill-ci.yml/badge.svg)](https://github.com/brunoulis/rust-engineering-guardrails/actions/workflows/skill-ci.yml)
![Skill v1.7.0](https://img.shields.io/badge/skill-v1.7.0-orange?style=flat-square)
![Auditor v1.5.0](https://img.shields.io/badge/auditor-v1.5.0-blue?style=flat-square)
![Auditor MSRV 1.96](https://img.shields.io/badge/MSRV-1.96-informational?style=flat-square)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

[Quick Start](#quick-start) · [Modes & Profiles](#modes--domain-profiles) · [Gate](#done-means-gate-passes) · [Auditor](#one-audit-one-report) · [CI & Config](#continuous-quality-ci--configuration) · [Memory & Cache Safety](#memory--disk-cache-safety) · [Ecosystem](#using-it-with-rust-anything-and-fast-anything)

</div>

---

Portable 3-skill AI agent suite (**`rust-engineering-guardrails`**, **`rust-gpui-guardrails`**, and **`rust-gpui-design-system`**) paired with **`rust-guardrails`**, a read-only Rust auditor. One command produces an evidence-based report covering **architecture, ownership, concurrency, safety, quality, and potential performance**—along with a **prioritized, verifiable refactoring plan**. The tool proposes changes; it never edits audited source code or `Cargo.lock`.

- **Built for AI coding harnesses** — works with Claude Code, Codex, Antigravity, Cursor, Gemini CLI, OpenCode, Windsurf, GitHub Copilot, Hermes Agent, Roo Code, and Cline.
- **Lean, progressive context** — [`SKILL.md`](SKILL.md) loads only the task mode, domain profile, and reference the current task actually needs.
- **Executable guardrails** — `rust-guardrails gate` turns prose rules into repeatable checks: assert strength ratchets, flaky-test repetition, recorded-literal detection, fixture protection, error-path tests, and port synchronization.
- **Zero-dependency core** — default AST analysis uses only `syn` 2 and `proc-macro2`; build with `--no-default-features` for the dependency-free heuristic core.
- **Ecosystem-friendly** — operates standalone on hand-written Rust or side by side with [rust-anything](https://github.com/erkamyaman/rust-anything) and [fast-anything](https://github.com/EL4CTEO/fast-anything).

```mermaid
flowchart LR
    Prompt["Task or Prompt"] --> Skill["SKILL.md"]
    Skill --> Mode["Mode (audit / implement / refactor / deep-refactor)"]
    Skill --> Profile["Profile (service / engine / library / ffi / prototype)"]
    Mode --> Refs["On-demand references and policies"]
    Profile --> Refs
    Refs --> Tool["rust-guardrails (report / gate / rules / bench-compare)"]
```

## Quick Start

### One-command universal install

No Node.js, npm, or full git clone is required. The installer installs the 3-skill suite (`rust-engineering-guardrails`, `rust-gpui-guardrails`, and `rust-gpui-design-system`), stores one canonical copy per skill, and creates symlinks (POSIX) or NTFS junctions (Windows) for every detected AI harness.

**macOS / Linux / WSL:**

```sh
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
```

Common flags: `--project .` (or `$env:RUST_RAILS_SCOPE="project"`) for a project-local install, `--agent <list>` to select harnesses, `--core-only` to install only `rust-engineering-guardrails`, `--skill <list>` to select suite skills, `--list-skills` to list the suite, `--with-tool` to build the auditor binary into `bin/` and auto-delete its `target/` cache, `--dry-run` to preview, and `--uninstall` to remove only managed files. See [INSTALL.md](INSTALL.md) for all flags, memory profiles, supported harnesses, `npx skills`, and manual installation.

### First run

```sh
# Agent-friendly audit summary (no target build required)
rust-guardrails report . --format agent

# Run the full executable gate on a trusted crate or workspace
rust-guardrails gate .

# View project-specific rules learned from user corrections
rust-guardrails rules .
```

<details>
<summary><strong>Building the optional auditor directly via Cargo</strong></summary>

The skill instructions do not require Rust to be installed. To build the optional auditor directly from source (auditor MSRV **1.96**; `clippy` and `cargo-llvm-lines` are optional—this MSRV is not imposed on audited projects):

```sh
cargo install --path tools/rust-guardrails --locked
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked
```

Build with `--no-default-features` for the zero-dependency Rust core (heuristic engine only).

</details>

## Modes & Domain Profiles

Task modes describe authorized workflows, **not** CLI subcommands. Read [`SKILL.md`](SKILL.md) first, then pick one mode and one domain profile.

### Task modes

| Mode | Goal | Edits code? | Example agent prompt |
| --- | --- | --- | --- |
| [`audit`](modes/audit.md) | Read-only investigation, evidence-backed findings, and prioritized plan | **No** | *"Use `rust-engineering-guardrails` in audit mode on this crate. Report what was skipped."* |
| [`implement`](modes/implement.md) | Smallest complete requested feature or bug fix with focused tests | Yes | *"Implement mode: add bounded retry handling using existing project errors and tests."* |
| [`refactor`](modes/refactor.md) | Scoped, behavior-preserving improvement backed by characterization tests | Yes | *"Refactor mode: split this ownership bottleneck without changing public contracts."* |
| [`deep-refactor`](modes/deep-refactor.md) | Justified architectural migration comparing alternatives with staged parity | Only if authorized | *"Deep-refactor mode: compare keeping modules vs extracting a workspace crate."* |

### Domain profiles

Profiles tune auditor severity and review emphasis independently of task mode. See [profiles/README.md](profiles/README.md) for full details.

| Profile | Primary focus | Key references |
| --- | --- | --- |
| `service` | Bounded admission, queues, memory, timeouts, shutdown, blocking isolation | [async-reliability](references/async-reliability.md), [security](policies/security-supply-chain.md) |
| `engine` | Hot paths, allocation/latency budgets, deterministic replay | [performance](references/performance.md), [parity](references/parity.md) |
| `library` | Public APIs, features/target/MSRV, error and serialization contracts | [type-safety](references/type-safety.md), [verification-intelligence](references/verification-intelligence.md) |
| `ffi` | Allocation/pointer/callback/handle ownership, ABI, unwind guarantees | [ffi](references/ffi.md) |
| `prototype` | Explicitly accepted debt with scheduled review (never relaxes soundness) | [continuous-refactoring](policies/continuous-refactoring.md) |

## Done means `gate` passes

```sh
rust-guardrails gate .                       # all checks
rust-guardrails gate . --skip test --format json
rust-guardrails gate . --repeat 5            # flaky or concurrency fix: 5 clean test runs
```

`gate` turns the guide's prose rules into executable checks. It prints one line per check; failing checks list their first locations (`--limit N`) and a `fix:` line naming the command or change to make. It exits `0` only when no check fails; a skipped check is reported as `skip`, never as `pass`. `--repeat N` runs `cargo test` N times and reports a test failing in only some runs as `failed k of N runs (intermittent)`; a build failure stops the repeats.

| Check | Fails when |
| --- | --- |
| `fmt` | `cargo fmt --all -- --check` reports a diff |
| `clippy` | `cargo clippy --locked --workspace --all-targets -- -D warnings` fails |
| `test` | `cargo test --locked --workspace --no-fail-fast` fails or runs zero tests |
| `source` | The AST engine is unavailable or a production file could not be parsed (syntactic checks would be incomplete) |
| `unfinished` | Production code contains `todo!` or `unimplemented!` |
| `panic-in-result-fn` | `unwrap()`, `expect(..)`, or `panic!` appears in a `fn` returning `Result`/`*Result`, unless the line or comment above says `// INFALLIBLE: <why>` |
| `unsafe-docs` | An `unsafe` block or `unsafe impl` lacks a `// SAFETY:` reason, or an `unsafe fn` lacks a `# Safety` doc |
| `test-count` | Fewer test functions, asserts, or strong asserts—or more `#[ignore]`d tests—than at the last passing gate. Strong: `assert_eq!`/`assert_ne!` (not against `true`/`false`) and `assert!(matches!(..))` with a specific pattern. Weak: `assert!(true)`, `is_ok()`-style checks, catch-all patterns like `Ok(_)` (increases are only reported). Other `assert!` forms are unrated. |
| `known-diffs` | Shown only when a crate has `known-diffs.jsonl`: fails on an entry without `fn`, `args`, `actual`, or `reason`, or listed twice. Notes entries added since the last passing gate. See [parity](references/parity.md) and [examples/differential-parity/](examples/differential-parity/). |
| `fixtures` | A protected file changed or disappeared since the last passing gate. Defaults: `*.snap`, `snapshots/`, `fixtures/`, `golden/`, `testdata/`, and `cases.jsonl` (override via `gate.fixtures`). User-approved changes pass with `--accept-fixture PATH`. |
| `recorded-literals` | 3+ literals the code *returns* also appear as expected test values (direct args of `assert_eq!`/`assert_ne!`, `ok` values of `cases.jsonl`), or production code reads the recording (`include_str!("cases.jsonl")`, `read_to_string` of a snapshot). Counts strings of 8+ chars and numbers with 5+ significant digits when returned unconditionally or from a branch comparing an input to a literal (name tables over enum variants and computed-condition branches are excluded). Mark real constants with `// recorded-literal: <why>`. |
| `error-tests` | A new error path that no test names by variant or matching string: `Err(Kind::Variant ..)`, `Err("message ..")`, `bail!`/`anyhow!`, or the same errors built by `.ok_or(..)`, `.ok_or_else(..)` or `.map_err(..)` (a `map_err` that only passes the error through is not one). Paths already untested at the first gate are recorded as existing debt. A baseline from auditor 1.3.0 or earlier does not know the combinator paths: they are listed and accepted once, on the first passing gate after the upgrade. |
| `pure-modules` | Only with `gate.pure` (or `--pure`): a matching module lacks `#![forbid(unsafe_code)]` (itself or in its crate root), or the globs match no file. |
| `write-scope` | Only with `gate.write_scope` (or `--write-scope`): a file changed against `--base` (default `HEAD`, including untracked files) falls outside the globs. The gate's own files and `rust/RULES.md` are exempt. |
| `port-sync` | Only with `gate.original` and `gate.port` (or `--original` and `--port`; setting only one fails): a file under `original` changed against `--base` without any change under `port`. Exempt via a `Port-Sync-Exempt: <reason>` line in a commit within `<base>..HEAD`; see [Keep the original and the port in step](references/parity.md). |

<details>
<summary><strong>Gate baseline mechanics, <code>[gate]</code> config & syntactic counting caveats</strong></summary>

- `--cargo-arg ARG` forwards feature flags to Clippy and tests.
- `--runner cargo|nextest|auto` selects the test runner for `gate` (default `cargo`). Explicit `--runner nextest` fails cleanly with install guidance when `cargo-nextest` is missing; nextest runs unit/integration tests (`doctests` are not run by nextest).
- `--format pr` renders a compact GitHub PR Markdown comment table for both `report` and `gate`.
- The test-count baseline lives at `.rust-guardrails/gate-baseline.json` (override with `--gate-baseline FILE`; commit it). It also stores fixture hashes, the known-diff count, and untested error paths with the detection version that found them (`error_detection`). It is created on the first passing gate and raised on every later pass unless `--no-update-baseline` is passed (for parallel worktree workers or read-only CI); a failing gate never lowers it.
- The committed version (`HEAD`) counts as well: `gate` enforces the stricter of the working copy and `HEAD`, so editing or deleting the working copy has no effect. Intended reductions require a person to commit the lowered or deleted file.
- The same rules can live in `.rust-rails.toml` under `[gate]` (`write_scope`, `pure`, `fixtures`, `original`, `port`); see [templates/rust-rails.toml](templates/rust-rails.toml).
- Counting is syntactic: `#[test]`-like attributes and `assert*!`/`debug_assert*!`/`prop_assert*!` in test code; tests generated inside macros such as `proptest!` are not counted. A weakened assert is caught only as a drop in strong asserts (`assert_eq!` → `assert!(r.is_ok())` fails; weakening an unrated `assert!(x > 0)` is not detected).

</details>

### Project rules & stall detection

```sh
rust-guardrails rules .                                  # print the rules to follow
rust-guardrails rules . --add "return typed errors in the public API, not String"
```

A correction the user makes once becomes a rule that future changes and other agents keep. Rules are `- ` bullets in `rust/RULES.md`—the same file and format used by `rust-anything rules`. Run from a `rust-anything` bridge crate, the command targets the original repository's file. Prose and headings are preserved, and adding a duplicate rule is a no-op. When rules exist, `gate` and `report --format agent` emit a one-line reminder.

`gate` also detects circular fixes. It records failing item counts (one per listed location) whenever the selected sources changed (unchanged reruns and runs with different check sets are ignored). If three changes in a row fail to beat the best earlier count, it prints `stalled:` and asks the agent to stop and show the user what still fails (matching `rust-anything`'s `trend.stalled`). JSON output includes `failing_items` and `stalled`. History is stored in `.rust-guardrails/gate-history.jsonl` with an adjacent `.gitignore`; a passing gate clears the attempts and keeps only its own result.

In Claude Code, an opt-in [Stop hook](INSTALL.md#optional-claude-code-stop-hook) (`rust-guardrails stop-hook`) reads that result and asks for the gate when Rust changed since its last full pass. It never builds or runs project code.

## One audit, one report

```sh
rust-guardrails report /path/to/project --profile service --format markdown --output audit.md
rust-guardrails report . --profile engine --hot 'crates/sim/**' --deep --format json
rust-guardrails report . --with clippy --criterion target/criterion --baseline before --candidate after --max-regression 5
rust-guardrails report . --format agent
rust-guardrails report . --changed --format agent          # incremental: only .rs files changed vs HEAD
rust-guardrails report . --changed-base main --format agent
```

Every report states **what was checked and what was skipped**, provides a summary matrix (dimension × severity), benchmark verdicts, and a refactoring plan. Each plan item includes its location, rule, confidence, rationale, three options (*keep as is*, *minimal fix*, *structural*), whether to *characterize first*, verification commands, and a *done when* criterion.

Incremental `--changed` / `--changed-base REF` (available on `report`, `audit`, and `triage`) scans only `.rs` files modified, added, staged, or untracked against `REF` (default `HEAD`, including unborn `HEAD`). It cannot be combined with `--write-baseline` or used with `gate`, and `--format guardrails` marks incremental scans as `INCOMPLETE` with an explicit omission.

### Output formats & exit codes

| Format | Flag | Purpose |
| --- | --- | --- |
| Text | `--format text` | Human-readable terminal summary |
| Agent | `--format agent` | Compact output for coding agents: one line per analyzer (`PASS`/`FAIL`/`UNVERIFIED`/`N/A`), top 10 medium+ groups as `sev rule file:lines -> minimal fix` (override with `--limit`), and a `fail-on` verdict. Baseline/exempt items are counted, not listed. `--verbose` adds info findings, evidence, verification recommendations, and limitations. |
| PR | `--format pr` | Compact GitHub PR Markdown comment table (summary + top actionable groups or gate failures with `fix:` commands) |
| Markdown | `--format markdown` | Shareable report ready for PRs or docs |
| JSON | `--format json` | Native report schema 2 with additive context, baseline, and verification fields |
| SARIF | `--format sarif` | SARIF 2.1.0 for GitHub Code Scanning and CI annotations |
| Guardrails family | `--format guardrails` | Additive export conforming to the [shared family report contract](contracts/README.md); distinguishes selected analysis from target runtime verification |

**Exit codes:** `0` = ok · `1` = `--fail-on SEVERITY` threshold reached **or** a requested analyzer failed (with a baseline, findings must be new/escalated and non-exempt) · `2` = malformed requested input.

### Layered analyzers

| Layer | Default | Builds project? | Confidence | Capabilities |
| --- | --- | --- | --- | --- |
| Source scan (**syn AST** engine) | on (`ast` feature) | no | syntactic | Ignores strings, comments, and test code: `#[cfg(test)]` (including `all(test, ..)`, not `any(test, ..)`), `#![cfg(test)]`, `#[test]`, files loaded by `#[cfg(test)] mod x;`, and `tests/`/`benches/` (`--include-tests` scans them). Understands loop bodies (not iterator/condition expressions), async context (left via `spawn_blocking`, `block_in_place`, thread spawns), cold error paths (`map_err`, `ok_or_else`, `return`), `SAFETY:` comments (same line, block above, or enclosing statement), and `# Safety` docs. Measures functions and types. |
| Source scan (heuristic engine) | fallback / `--engine heuristic` | no | heuristic | Blanks literals and comments first, then applies the text rules. Used for files `syn` cannot parse (reported as `parse_fallback`). |
| `cargo metadata --frozen` | on | no (read-only; no network, no `Cargo.lock` writes) | measured | Workspace members, internal edges, dev-dependency cycles, duplicate crate versions, `features = ["full"]`, wildcard/git deps, build scripts/proc-macros, mixed editions, transitive counts. Falls back to `--no-deps` without a lockfile. |
| `cargo clippy` | `--with clippy` | **yes** | compiler | Type-aware lints plus 12 extra audit lints (e.g. `undocumented_unsafe_blocks`, `redundant_clone`, `needless_collect`, `large_futures`) mapped to dimensions. Runs with `--locked` and `--cap-lints warn` so `#![deny(..)]` cannot hide lints. Paths resolve against the workspace root; matching syntactic findings merge as *confirmed* (capped at high). Only real `rustc` `E…` errors are blockers. |
| `cargo llvm-lines` | `--with llvm-lines` or `--llvm-lines-file` | **yes** | measured | Functions dominating LLVM IR (monomorphization → compile time, binary size). Runs `--locked`. |
| Benchmarks | `--criterion DIR --baseline A --candidate B` or `--hyperfine A.json B.json` | no | measured | Per-benchmark verdict (*improved*, *regressed*, *inconclusive*). Requires non-overlapping valid CIs at the same confidence level **and** change exceeding `--noise` (default 2%). Missing/invalid uncertainty or unmatched names are errors, never empty passes. Hyperfine uses 95% Student-t intervals (conservative df=30 bound above 31 samples). See [references/performance.md](references/performance.md). `--max-regression` turns a regression into a blocker. |

**Source scope & discovery:** Default selection uses Git-selected files when available (with optional Git; otherwise reports filesystem fallback). `--include-ignored` broadens to the filesystem view. VCS/tool caches, child repositories, worktree stores, and Cargo target/cache directories remain excluded; module directories like `src/build/` stay in scope when selected. At a root without `Cargo.toml`, metadata and build-backed analyzers discover nested projects from the same inventory, deduplicate Cargo workspace identities, and report per-manifest provenance. Path-directed test modules and their transitive helpers are excluded unless production also uses them. Adjacent unsafe prose without a `SAFETY` label stays a medium review signal, and labeled comment evidence is explicitly unverified. See [policies/source-scope.md](policies/source-scope.md).

> [!WARNING]
> **Security and side effects:** `gate`, `--with clippy`, and `--with llvm-lines` **compile the target**, so build scripts and proc-macros execute; `gate` also **runs the target's tests**. Use them only on trusted code. Cargo writes build artifacts to the target's `target/` directory; `gate` writes only inside `.rust-guardrails/` (baseline and run history); `rules --add` writes only `rust/RULES.md`. Audited sources and `Cargo.lock` are never modified.

### Additional commands

```sh
rust-guardrails bench-compare --criterion target/criterion --baseline main --candidate new [--max-regression 5] [--format json]
rust-guardrails explain                  # list every rule
rust-guardrails explain spawn_in_loop    # playbook for one rule
rust-guardrails rules .                  # project rules in rust/RULES.md (--add TEXT appends one)
rust-guardrails doctor .                 # check toolchain, Git, config and baseline readiness
rust-guardrails init . [--dry-run|--force]  # generate a validated .rust-rails.toml
rust-guardrails watch . [--changed-base REF] [--interval-ms N] [--once|--max-cycles N]  # incremental delta watcher
rust-guardrails audit  . --format json   # legacy candidate list (pre-1.0 schema 1 + "engine")
rust-guardrails triage .                 # legacy per-file inspection queue
rust-guardrails topology .               # raw cargo metadata --no-deps
```

## Auditor severity

How the auditor classifies its findings. For judging the real severity of a defect in code review, follow the [engineering guide's policy](engineering-guide.md#3-severity-and-decision-policy).

- Pattern matches never become **blocker**. Only compiler errors and benchmark regressions beyond an explicit `--max-regression` budget do.
- Missing unsafe explanations and `# Safety` sections are **medium documentation review**. Matching Clippy warnings confirm the documentation convention, not unsoundness. Compiler errors remain blockers and failed requested analyzers still fail configured gates.
- Per-iteration clone/allocation candidates stay at **info** unless the file is a declared hot path (`--hot`). No blanket ban on `clone`, `collect`, or `Vec` in cold code.
- Profiles shift emphasis: spawn-in-loop and unbounded-channel signals stay medium in `service` until admission/backlog bounds are reviewed; `library` raises `unwrap`/`panic`/`process::exit`; `ffi` raises `unsafe impl`/`transmute`; `prototype` lowers quality debt.
- Thresholds (`--max-file-lines` 1000, `--max-fn-lines` 80, `--max-fields` 15, `--max-methods` 30) are project choices. A wide type with few methods is reported as a data record (info), not a God object.

## Continuous quality, CI & configuration

```sh
# 1. Record debt baseline once (review separately from CI)
rust-guardrails report . --write-baseline rust-baseline.json --format json --output audit.json

# 2. Gate CI on new/escalated high+ findings and emit SARIF
rust-guardrails report . --baseline rust-baseline.json --fail-on high --format sarif --output audit.sarif

# 3. Include saved cargo-audit evidence
rust-guardrails report . --audit-json cargo-audit.json --format markdown
```

- **Debt baselines ([continuous refactoring](policies/continuous-refactoring.md)):** Gates compare new/escalated findings, preserve duplicate counts, and still fail when requested analyzers fail. Line movement is stable; changed excerpts or file renames may need reconciliation. Criterion retains `--criterion DIR --baseline NAME`; add `--debt-baseline FILE` when using both.
- **Project config ([project profile](policies/project-profile.md)):** Copy [templates/rust-rails.toml](templates/rust-rails.toml) to `.rust-rails.toml`, or pass `--config FILE`. CLI flags take precedence. The native parser supports a documented strict TOML subset and rejects unsupported syntax. Scan settings and CI severity apply automatically; edition/MSRV, allocation, unsafe, and determinism contracts are visible **review inputs, not verified results**. Exceptions require exact rule/path, reason, owner, maximum severity, and expiry, and remain visible in reports.
- **Security imports ([security policy](policies/security-supply-chain.md)):** `--audit-json` validates saved `cargo-audit` data; it does not run a scan, verify freshness/lockfile identity, or prove exploitability. Pair with dedicated audit/deny/vet and secret-scanning gates.
- **Verification & evidence ([verification-intelligence](references/verification-intelligence.md), [evidence assessment](policies/evidence-assessment.md)):** Recommendations select techniques by signals/profile with prerequisites and `not_run` status—no Miri, Loom, properties, mutation testing, or sanitizer runs are implied. Unknown dimensions stay visible with no automatic composite score.

## Memory & disk-cache safety

For RAM- and disk-constrained machines, prefer the bundled wrapper scripts over raw `cargo` / auditor invocations (see [INSTALL.md](INSTALL.md) for full RAM profile thresholds):

- **Safe execution wrapper (`scripts/run-guardrails.sh` / `run-guardrails.ps1`):** inspects live RAM and disk space, caps `CARGO_BUILD_JOBS` and `RUST_TEST_THREADS`, adds `--low-memory` automatically when RAM is tight, refuses to start under critically low RAM/disk (exit `75`, notices on `stderr` so `stdout` stays valid for JSON/SARIF/agent output), and deletes the skill's `target/` cache after lazy builds.
- **Safe Cargo cache cleanup (`scripts/clean-cache.sh` / `clean-cache.ps1`):**
  ```sh
  <skill>/scripts/clean-cache.sh ~/Development --sweep --dry-run
  <skill>/scripts/clean-cache.sh ~/Development --sweep
  ```
  Defaults to 14-day retention + 25 GB LRU cap; also supports `--older-than-days`, `--budget-gb`, `--include-cargo-cache`, `--all`, and `--if-over-mb N`. Never follows symlinks and never removes a `target/` directory without a sibling `Cargo.toml`.
- **Build-speed & disk hygiene ([references/verification.md](references/verification.md#build-speed-memory-and-disk-cache-hygiene)):** prefer scoped `cargo check` / `cargo clippy` over `cargo build` during iteration, suggest lightweight `[profile.dev]` debuginfo (`"line-tables-only"` or `0`) for new projects, document opt-in `sccache` and OS-appropriate fast linkers (`mold`/`lld` on Linux, `lld-link` on Windows, native Xcode `ld` on macOS) in `~/.cargo/config.toml`, and note `cargo sweep --time 30` / `cargo cache -a` as optional ecosystem alternatives.

## Using it with rust-anything and fast-anything

[rust-anything](https://github.com/erkamyaman/rust-anything) ports code from other languages to Rust one unit at a time, and [fast-anything](https://github.com/EL4CTEO/fast-anything) swaps one hot function of a slow app for a Rust port verified on recorded calls; this skill keeps the Rust either produces sound. Install them side by side—they use distinct names, commands (`rust-anything`, `fast-anything`, `rust-guardrails`), and state files (`rust-anything.json`, `.rust-anything/`; `.fast/state.json`; `.rust-rails.toml`, `.rust-guardrails/`).

**Choose by the job:** one hot pure function swapped in place → **fast-anything**. A unit, module, batch, whole app, or intended differences from the original → **rust-anything**. Never use both for one function. This skill is not a third way to port—it judges the Rust of both and of hand-written code.

| | rust-anything | fast-anything | this skill / `rust-guardrails` |
| --- | --- | --- | --- |
| Use for | Migrating a unit, module, or whole app to Rust; batches; intended differences | Swapping one hot pure function in place, verified on recorded calls + held-out cases | The Rust quality of every port and of hand-written Rust |
| Ports live in | `<repo>/rust/<crate>/` (`rust-anything.json`, `bridge@N`) | `<project>/.fast/ports/<id>/` (`.fast/state.json`) | n/a |
| Agent writes | `src/port.rs` only | `src/lib.rs` (Python, Node/TS) or `src/port.rs` (other languages) | n/a |
| Proof | `rust-anything diff` / `gate` on `cases.jsonl` | `fast-anything verify` on `recordings.jsonl` + held-out calls | `rust-guardrails gate` on each crate |
| Corrections | `rust/RULES.md` (`rules --add`) | None of its own: agents read `rust/RULES.md` (this skill) | `rust/RULES.md` (`rules --add`) |

A port is done when its own tool's proof **and** `rust-guardrails gate <crate>` both pass (`rust-anything gate <crate>`, or `fast-anything verify <id>` and `rust-guardrails gate .fast/ports/<id>`). When both tools are used in one repository, `rust-guardrails gate .` at the repository root must pass too: `port-overlap` and `fast-anything-sync` need both tools' state and do not run from inside a port crate (the gate prints a `cross-tool:` note there).

<details>
<summary><strong>Cross-tool gate rules & <code>rust-anything</code> bridge specifics</strong></summary>

What `gate` leaves to each tool:

- **rust-anything:** the generated bindings of a bridge crate (listed below).
- **fast-anything:** a port is a crate under `.fast/ports/<id>/`. In a native-language port (one with `src/port.rs`) the generated glue `src/lib.rs` is left to `fast-anything verify`; in a Python or Node/TS port `src/lib.rs` is the agent's file and is checked as usual. The scope note counts both: `N production files parsed (K generated binding file(s) left to <tools>)`, with `rust-anything gate`, `fast-anything verify` or both.
- **`test`:** in any extension crate (`pyo3` with `extension-module`, or `napi`), a `cargo test` that fails only because Python or Node host symbols cannot be linked skips that project with `extension module: cargo test cannot link it here; <proof>`. For a tool's port the proof is its command (`fast-anything verify <id>`, `rust-anything gate <crate>`); for any other extension crate it is testing through its host. A workspace root with members keeps the failure, since a skip would leave the members untested: members listed in `[workspace]`, or path dependencies, which Cargo makes members implicitly. Any other failure stays a FAIL, and a skip is not a pass.
- **`recorded-literals`, `error-tests`:** fast-anything's `recordings.jsonl` (git-ignored, so read by path) counts like rust-anything's `cases.jsonl`. Recordings are not fixture-protected, because fast-anything re-records them. A port that returns three or more distinct recorded strings of 8+ characters (or numbers of 5+ significant digits) as literals fails `recorded-literals`: compute them, or mark a deliberate table entry with `// recorded-literal: <why>` on its line.
- **`port-overlap`:** FAIL when both tools have the same function enabled. A rust-anything export is enabled only when its own unit's block in the original swaps it, so after `enable --only`/`--partial` the functions left to the original are free for fast-anything. It compares exported functions (`exports` in `rust-anything.json`), not the methods of ported `classes`. A function enabled in one tool and disabled in the other (moving between tools) passes with a note. A `rust-anything.json` without `crate_name` fails.
- **`fast-anything-sync`:** FAIL when an enabled port's recorded source text is no longer in its original, so the port no longer matches it. A disabled stale port passes with a detail line: fast-anything does not enable a stale port. The summary counts compared ports and those without recorded sources (older state files), which are not compared.
- **Commands in `fix:` lines** name the fast-anything port id from `.fast/state.json` (its folder name replaces `:`, `/` and `\` with `.`) and add `-C <project>` when the project is not the gate root, for example `fast-anything -C services/app port <id>`, then `verify <id>`. Without a state entry the folder name stands in, and the line says so.
- **`write-scope`:** both tools' `enable` edits the original module. With `gate.write_scope` set, include those files, or gate before enabling.

`rust-anything` specifics:

- In a bridge crate (`rust-anything.json` with a `rust-anything/bridge@N` schema beside `Cargo.toml`), `report` and `gate` skip the generated bindings (`src/lib.rs`, `js.rs`, `pinned.rs`, `pyconv.rs`, `pynum.rs`, `rbconv.rs`, `utf16.rs`, `wire.rs`). The agent may not edit them, and `rust-anything gate` checks them. The `source` line and report scope note give the count. `src/port.rs` and any other hand-written file are checked as usual.
- The skill rules agree: shared `// INFALLIBLE: <why>` marker (any nonempty reason), `// SAFETY:` comments, `#[expect(lint, reason = "...")]`, fmt/Clippy `-D warnings`, and a test ratchet.
- `rust-anything` decides the workflow: plan approval, the unit's end state, `src/port.rs` as the only file written, behavior kept bug for bug, and `known-diffs.jsonl` for intended differences. This skill's architecture and refactoring steps do not override it inside a port.
- Corrections are shared: both tools read and append the same `rust/RULES.md` bullets, and stall detection follows the same three-changes rule.
- `gate` never writes `Cargo.lock`. If it is missing or stale in a bridge crate, the `fix:` line points to `rust-anything build <crate>`, which writes it.
- With zero unit tests, our `test` check fails and asks for tests in `src/port.rs`, as `rust-anything`'s own guide does. Its recorded cases are not Rust tests.

</details>

## Repository Map

Read [`SKILL.md`](SKILL.md) first, then load only the reference you need (for example [refactoring](references/refactoring.md), [crate-boundaries](references/crate-boundaries.md), [type-safety](references/type-safety.md), [async-reliability](references/async-reliability.md), [performance](references/performance.md), [ffi](references/ffi.md), or [native-layout](references/native-layout.md)). Record decisions with [templates/refactor-plan.md](templates/refactor-plan.md) and [templates/crate-decision.md](templates/crate-decision.md).

| Path | Purpose |
| --- | --- |
| [`SKILL.md`](SKILL.md) | Consumer entry point, rules, cross-tool summary, and reference index |
| [`skills/`](skills/) | Self-contained companion skills: [`rust-gpui-guardrails`](skills/rust-gpui-guardrails/SKILL.md) and [`rust-gpui-design-system`](skills/rust-gpui-design-system/SKILL.md) |
| [`engineering-guide.md`](engineering-guide.md) | Full engineering philosophy, non-negotiable behavior, and severity policy |
| [`modes/`](modes/) | `audit`, `implement`, `refactor`, and `deep-refactor` procedures |
| [`profiles/`](profiles/README.md) | Domain emphasis for `service`, `engine`, `library`, `ffi`, and `prototype` |
| [`policies/`](policies/) | Source scope, project profile, continuous refactoring, security, and evidence assessment |
| [`references/`](references/) | Conditional deep dives (ownership, async, concurrency, FFI, parity, performance, UI) |
| [`templates/`](templates/) | `.rust-rails.toml`, `refactor-plan.md`, `crate-decision.md`, CI workflow, agent rule snippets, opt-in [subagent templates](templates/subagents/README.md) |
| [`scripts/`](scripts/) | RAM/disk-safe wrappers (`run-guardrails.*`) and Cargo cache cleaner (`clean-cache.*`) |
| [`tools/rust-guardrails/`](tools/rust-guardrails/) | Independent `rust-guardrails` auditor crate (`ast` default + zero-dep core) |
| [`contracts/`](contracts/README.md) | Optional shared family export schema (`guardrails-report.schema.json`) |
| [`examples/`](examples/) | Runnable fixtures: [differential-parity](examples/differential-parity/), [ffi-contract](examples/ffi-contract/), [verification-contracts](examples/verification-contracts/) |
| [`docs/`](docs/) | [Sample report](docs/sample-report.md), [validation history](docs/validation-history.md), and maintainer [pitfalls](docs/pitfalls.md) |

## Limitations

- Git ignore selection is optional; fallback without Git can include ignored source copies. `--include-ignored` intentionally broadens scope. Tracked sources stay selected even when matched by an ignore pattern. AST test-module discovery does not expand macros or `cfg_attr` paths; unsafe comment classification is lexical evidence, not semantic verification.
- No type information in the AST engine: `.clone()` on an `Arc` and on a `Vec` look identical. Use `--with clippy` for type-aware confirmation.
- Known filesystem I/O is matched by explicit `std::fs` operation spelling; pure values like `Permissions::clone` are not I/O. Aliases, re-exports, and method receiver types are unresolved, so calls can be missed or shadowed.
- Context is lexical: calls through helper functions, trait dispatch, and macro-generated code are not followed. Only well-known macro bodies (`format!`, `println!`, `vec!`, `assert*!`, …) are inspected.
- `sync_lock_in_async` fires only for `.lock()/.read()/.write()` followed by `.unwrap()`/`.expect()` (`std` locks). A bare `parking_lot` `.lock()` cannot be distinguished from an async lock future without types; `--with clippy` (`await_holding_lock`) covers it.
- `large_type` merges same-named types from different modules.
- `--with clippy` lints all targets, including test code, so Clippy findings can point into `#[cfg(test)]` code that the syntactic scan skips (see [docs/sample-report.md](docs/sample-report.md), R9).
- `llvm-lines` measures compile-time IR volume, not runtime speed. Benchmark verdicts are only as good as the workload and machine noise.
- `syn` 2 is pinned for API stability. Files with syntax it cannot parse fall back to the heuristic engine, and the report notes it.

## Validation

CI runs the [verification commands](AGENTS.md#verification-commands) across Linux, macOS, and Windows, and the auditor passes its own gate (`rust-guardrails gate tools/rust-guardrails`). Earlier release validation records are archived in [docs/validation-history.md](docs/validation-history.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for reproducible problems, valid counterexamples, positive/negative tests, version-matched documentation, and safety requirements. [CI](.github/workflows/skill-ci.yml) covers the default AST engine, dependency-free core, Clippy integrations, and executable examples on Linux, macOS, and Windows.

## License

MIT. See [LICENSE](LICENSE).
