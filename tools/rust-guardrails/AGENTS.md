| Project rules (`rules`) | `src/project_rules.rs` | Shares `rust/RULES.md` and its bullet format with rust-anything; reminders in `src/gate.rs` and `src/report.rs`; `tests/gate.rs` |
# Maintaining the rust-guardrails auditor

These scoped instructions supplement [the repository instructions](../../AGENTS.md).
They apply to this independent binary crate, not to audited Rust projects. Paths
below are relative to this directory; command examples run from the repository root.

## Execution and responsibility map

`src/main.rs` dispatches `src/cli.rs`, resolves config, runs the selected source
inventory and analyzers, then applies baseline/exception/gate decisions and emits
the chosen format. Follow that flow before changing a shared `Finding`.

| Task | Owner | Other affected code and focused regression |
| --- | --- | --- |
| Add a rule | `src/rules.rs`; `src/scan/ast.rs` or `src/scan/heuristic.rs` | `src/model.rs`, `src/scan/mod.rs` profile adjustments; inline unit tests and `tests/cli.rs` |
| Correct syntax/cfg/context false positives | `src/scan/ast.rs`, `src/scan/mod.rs` | `tests/ast_precision.rs`; retain production near-miss and shared-module cases |
| Git/filesystem scope and exclusions | `src/scope.rs`; `src/glob.rs` | `src/scan/mod.rs`, `src/discovery.rs`; `tests/scope.rs`, `tests/discovery.rs` |
| Cargo workspace identities and metadata | `src/discovery.rs`, `src/analyzers/metadata.rs` | Paths rebased through `src/analyzers/mod.rs`; `tests/discovery.rs` and unit tests |
| Build-backed analyzer | `src/analyzers/clippy.rs`, `src/analyzers/llvm_lines.rs` | `src/main.rs`, `src/report.rs`; parser units and opt-in `tests/cli.rs` integrations |
| Benchmark ingestion/verdict | `src/analyzers/bench.rs` | `src/main.rs` budget gate; valid/invalid Criterion and Hyperfine fixtures in `tests/fixtures/`, `tests/cli.rs` |
| CLI/config | `src/cli.rs`, `src/config.rs` | `src/main.rs`, `../../templates/rust-rails.toml`; `tests/config.rs`, `tests/cli.rs` |
| Baselines and gate exceptions | `src/baseline.rs`, `src/config.rs`, `src/main.rs` | `tests/baseline.rs`, `tests/config.rs`; rendering and failure checks |
| Native output and ranking | `src/report.rs`, `src/sarif.rs`, `src/legacy.rs`, `src/json.rs` | `src/model.rs`, `src/rules.rs`; `tests/cli.rs`, `tests/baseline.rs`; `--format agent` in `tests/gate.rs` |
| Claude Code `stop-hook` | `src/stop_hook.rs` | Reads the `last` record `src/gate/mod.rs` writes to the gate history; `tests/stop_hook.rs` |
| `gate` checks and test-count baseline | `src/gate.rs` | Gate hits and `count_tests` in `src/scan/ast.rs` (kept out of `findings`, so report IDs/baselines do not change); inline units and `tests/gate.rs` |
| Family export | `src/report.rs` (`to_guardrails_json`) | `../../contracts/`, `tests/guardrails.rs`; check provenance and incomplete coverage |
| Security import/recommended checks | `src/security.rs`, `src/verification.rs` | `tests/security_verification.rs`; preserve imported-vs-executed distinction |

## Detector and evidence contracts

- The rule registry owns stable IDs, defaults, explanations, keep/minimal/structural
  choices and verification suggestions. Engine matching and profile severity
  adjustment are separate responsibilities; update each deliberately.
- Reproduce a positive and a legitimate counterexample before changing a detector.
  For a false positive, narrow the actual context and retain a dangerous near miss;
  do not exclude a whole file family or lower every rule's severity for one case.
- Default AST uses `syn` without type resolution or general macro expansion.
  Unsupported syntax falls back visibly to heuristics. Core builds must still work
  without `syn`/`proc-macro2`; avoid leaking AST imports across feature gates.
- Preserve shared selected source/manifest inventory, production reachability,
  explicit test inclusion, Git selection and visible filesystem fallback. The
  fixture `tests/fixtures/layout/src/build/` is source; cache exclusions must not hide it.
- `RUST_ANYTHING_GENERATED` in `src/scan/mod.rs` mirrors the `GENERATED` list in
  rust-anything's `src/gate.rs`; update both together. Only a `rust-anything/bridge@N`
  manifest marks files; `tests/gate.rs` keeps a front-door counterexample.
- Keep the fast-anything detection (`scan::is_fast_anything_port`, the `.fast/ports/<id>/`
  layout, recordings and `state.json` reads) in sync with fast-anything's `src/state.rs`,
  `src/native.rs`, `src/pipeline.rs` (id-to-folder mapping) and `src/main.rs` (`-C`), and the rust-anything
  detection with its `src/gate.rs` and `src/enable.rs` (the `enable` block that `port-overlap`
  reads: marker lines and the swapped-name list of `python_block`/`js_block`; `powershell_block`
  lists none); a format change in either needs a fixture here.
- Syntactic clone/allocation candidates remain contextual leads; `--hot` and profile
  changes do not create measured runtime facts. Unsafe documentation is medium
  review evidence, not proof of soundness or a blocker based on a token match.
- Keep compiler blockers separate during corroboration. Requested analyzer failure
  must still fail configured gates; no missing evidence may become a clean pass.
- Preserve full baseline counts, rule/path/evidence identity and escalation. A
  write-baseline operation must not erase the gate outcome of that same run.
- `--baseline` has benchmark-name meaning with Criterion; debt comparison then uses
  `--debt-baseline`. Config CLI precedence and strict supported syntax are contracts.
- Native outputs keep their schemas. Family export preserves original severity and
  confidence; Rust `blocker` has null normalized severity. Empty/unreadable/failed
  requested analysis remains incomplete; unrun target tests remain unverified.
- Default source/metadata analysis must not edit target source or `Cargo.lock`.
  Build-backed analyzers are explicit trusted-code choices; maintain `--locked`
  behavior, failure propagation and path provenance. Do not execute report text.

## Focused verification

From the repository root, use Cargo's named integration targets to run the tests
for a changed boundary, for example:

```sh
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --test ast_precision
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --test scope --test discovery
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --test config --test baseline
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --test cli --test guardrails
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --test security_verification
```

Run affected inline unit tests too, then the root's default/core tests, formatting
and both Clippy checks for substantive tool changes. Default `cargo test` omits
build-backed integrations marked `#[ignore]`; the root `-- --ignored` command
executes them. Never force AST-only tests through the core using `--include-ignored`.
Report actual counts and omissions rather than copying historical README totals.

Use fixtures to test actual parsing, attribution, failure and gate behavior, not
only snapshots of wording. Baseline/report changes need legacy and new format
consumer checks. Native JSON tests do not by themselves prove conformance to the
vendored JSON schema; identify the schema validator used, or leave that unverified.

`rust-guardrails gate tools/rust-guardrails` is this crate's done-check. It reads
`.rust-rails.toml` (fixtures excluded) and compares test/assert counts against the
committed `.rust-guardrails/gate-baseline.json`; a passing gate raises it, so commit
the updated file. Deleting it to accept fewer tests is the user's decision.

No source generator is configured for this crate. `target/` is Cargo output;
saved benchmark/llvm-lines fixtures are test inputs, not new performance results.
Read `../../references/performance.md` before changing statistical verdicts and
`../../policies/source-scope.md` before changing inventory or test-code exclusion.
