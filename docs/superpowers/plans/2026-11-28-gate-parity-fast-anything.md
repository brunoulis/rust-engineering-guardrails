# Gate integrity, differential diagnostics, and rust-anything + fast-anything together — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish the remaining ideas of the analysis document (block 2: gate checks; block 3: differential example) and make this skill, rust-anything and fast-anything work well together in one repository: each tool owns its part, none fails on another's files, and the gate catches the conflicts between the two porting tools.

**Architecture:** Gate checks extend `tools/rust-guardrails/src/gate/` (orchestration in `mod.rs`, anti-shortcut checks in `integrity.rs`, a new `tools.rs` for cross-tool state) and the syntactic engine in `src/scan/ast.rs`; the baseline stays schema 1 with additive optional fields. Differential ideas live in the runnable `examples/differential-parity`. fast-anything support mirrors the rust-anything support already in `src/scan/mod.rs` (detect the tool's crates, leave its generated files to it, adapt `fix:` lines). A `port-overlap` check reads both tools' state files (`rust-anything.json`, `.fast/state.json`) to stop two swaps of one function, and prose in SKILL.md, README and templates says which tool to use when and how a function moves from one to the other.

**Who owns what (all three in one repository):**

| | rust-anything | fast-anything | this skill / `rust-guardrails` |
| --- | --- | --- | --- |
| Use for | migrating a unit, a module or a whole app to Rust; batches; intended differences | swapping one hot pure function in place, verified on recorded calls with held-out cases | the Rust quality of every port and of hand-written Rust |
| Ports live in | `<repo>/rust/<crate>/` (`rust-anything.json`, `bridge@N`) | `<project>/.fast/ports/<id>/` (`.fast/state.json`) | — |
| Agent writes | `src/port.rs` only | `src/lib.rs` (Python, Node/TS) or `src/port.rs` (other languages) | — |
| Proof | `rust-anything diff` / `gate` on `cases.jsonl` | `fast-anything verify` on `recordings.jsonl` + held-out calls | `rust-guardrails gate` on each crate |
| Corrections | `rust/RULES.md` (`rules --add`) | none of its own: agents read `rust/RULES.md` (this skill) | `rust/RULES.md` (`rules --add`) |

**Tech Stack:** Rust 1.96 (edition 2021), `syn` 2 / `proc-macro2` behind the `ast` feature, no new auditor dependencies; example crate uses `serde_json =1.0.154`, `proptest =1.9.0`.

**Spec:** the pasted analysis document (sections "Ideas de la migración de la Messages API de Anthropic a Rust", ideas 1, 2, 3, 4, 8, 14, 15) plus the block plan agreed in conversation on 2026-11-28, and fast-anything at commit `e3d8635` (`skills/fast-anything/SKILL.md`, `src/state.rs`, `src/pipeline.rs`, `src/python.rs`, `src/native.rs`).

## Global Constraints

- MSRV `rust-version = "1.96"`, edition 2021; the auditor gains no dependency.
- `--no-default-features` (no `syn`) must build and pass Clippy; AST-only checks report `FAIL ... not verified (AST engine unavailable)`, never `pass`.
- A check that did not run is `FAIL` or `skip`, never `pass`.
- Baseline stays `"tool": "rust-guardrails-gate", "schema_version": 1`; new fields are optional and absent in older files means "first record".
- Report schema 2, legacy schema 1 and SARIF output do not change.
- The gate never writes `Cargo.lock`; cargo commands keep `--locked`.
- fast-anything's own rules win inside its ports: write only `src/lib.rs` (Python, Node/TS) or `src/port.rs` (Ruby, Java, Kotlin, Go, PHP, C, C++, C#, R), never edit recordings or the original function, enable only after `fast-anything verify` passes.
- rust-anything's rules win inside its bridge crates, unchanged from 2026-11-28: one unit at a time, `src/port.rs` only, behavior kept bug for bug, `known-diffs.jsonl` only with the user's yes.
- Each tool's state files are read, never written: `rust-anything.json`, `cases.jsonl`, `.fast/state.json`, `recordings.jsonl`. The only shared file this skill writes is `rust/RULES.md` (`rules --add`), in rust-anything's format.
- Between the two porting tools, one function has one owner; moving it means disabling it in the other first.
- Edit Rust containing backslashes with exact replacements, never perl/sed one-liners (`docs/pitfalls.md`).
- `cargo fmt --check` per manifest (the tool's `rustfmt.toml` differs from the examples').
- Each task ends with one commit ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; push only when the user asks.

## Review Focus

- A baseline written before this plan (no `strong`/`weak` counts) must not fail `test-count`; it records the new counts on the next pass. Test in Task 1.
- Existing `assert!(r.is_ok())` in a project is accepted at the first gate; only an *increase* of weak assertions or a *decrease* of strong ones fails. Test in Task 1.
- A test that fails in every `--repeat` run is reported as `failed N of N`, not as intermittent. Test in Task 2.
- `port-sync` with only uncommitted changes has no commit to carry an exemption trailer; the `fix:` line must say to commit with the trailer or use `--base`. Test in Task 3.
- An app root holding a normal crate and extension ports of either tool: only an extension crate whose test build fails to link skips `cargo test`; the normal crate is still tested and a real test failure is still `FAIL`. Test in Task 8.
- One function ported by both tools and swapped in by both (`fast-anything enable` plus a `>>> rust-anything:` block in the same original module): `port-overlap` must fail and say which port to disable. Test in Task 10.
- A repository with both tools and a normal crate, gated from the root: every crate is found once, each tool's generated files are skipped, and the summary names what was left to which tool. Test in Task 12.

---

### Task 1: Weakened assertions fail `test-count`

**Files:**
- Modify: `tools/rust-guardrails/src/scan/mod.rs` (`TestCounts`)
- Modify: `tools/rust-guardrails/src/scan/ast.rs` (`count_tests` → inner `Counter::visit_macro`)
- Modify: `tools/rust-guardrails/src/gate/mod.rs` (`Baseline::parse`, `Baseline::write`, `Baseline::merge`, `test_count_check`, `total`)
- Test: inline tests in `ast.rs` and `gate/mod.rs`; `tools/rust-guardrails/tests/gate.rs`

**Interfaces:**
- Produces: `TestCounts { tests, asserts, ignored, strong: usize, weak: usize }` (all `usize`, `Default`, `PartialEq`).
  - `weak`: `assert!(true)`, `assert!(x.is_ok() | is_err() | is_some() | is_none())`, and `assert!(matches!(x, P))` where `P` is exactly `Ok(_)`, `Err(_)`, `Some(_)`, `None` or `_`.
  - `strong`: `assert_eq!`, `assert_ne!`, `debug_assert_eq!`, `debug_assert_ne!`, `prop_assert_eq!`, `prop_assert_ne!`, and any other `assert!(matches!(x, P))` (a specific variant or literal, e.g. `Err(E::Empty)`). Other `assert!` forms count in `asserts` only.
- Baseline per-file JSON gains optional `"strong"`, `"weak"`; `merge` keeps the larger `strong`, the smaller `weak`.

- [ ] **Step 1: Write the failing tests**
  - `ast.rs`: `classifies_strong_and_weak_assertions` — in a `#[cfg(test)]` module with `assert_eq!(f(), 3)`, `assert!(matches!(g(), Err(E::Empty)))`, `assert!(h().is_ok())`, `assert!(matches!(h(), Ok(_)))`, `assert!(true)`, `assert!(x > 3)`: `count_tests(src, false) == TestCounts { tests: 1, asserts: 6, ignored: 0, strong: 2, weak: 3 }`.
  - `gate/mod.rs`: `weakened_assertions_fail` — before `{strong: 2, weak: 0}`, now `{strong: 1, weak: 1}` for `tests/it.rs` gives `Status::Fail` and details `["tests/it.rs: strong asserts 2 -> 1, weak asserts 0 -> 1"]`; and `old_baselines_without_strength_pass` — a baseline parsed from JSON without `strong`/`weak` passes against any counts.
  - `tests/gate.rs`: `replacing_assert_eq_by_is_ok_fails` — with the existing `TESTS` constant (2 strong, 1 weak), pass, then rewrite `assert_eq!(demo::parse("1"), Ok(1));` as `assert!(demo::parse("1").is_ok());` → stdout contains `FAIL  test-count` and `tests/it.rs: strong asserts 2 -> 1, weak asserts 1 -> 2`.
- [ ] **Step 2: Run them, expect FAIL** — `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked strong` and `--test gate replacing_assert_eq`: compile errors (`strong` unknown).
- [ ] **Step 3: Implement** the classification in `Counter::visit_macro` (parse the macro body with `Punctuated::<Expr, Token![,]>::parse_terminated`; reuse `pattern_has_literal` for `matches!`). Extend `test_count_check`: fail if total `strong` drops or total `weak` rises (only when the baseline has the fields); per-file detail lists only the worsened fields; the pass summary appends `, S strong / W weak`.
- [ ] **Step 4: Run** the three tests, then `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked` and `--no-default-features`: all PASS.
- [ ] **Step 5: Self-gate** — `rust-guardrails gate tools/rust-guardrails` passes and rewrites the committed baseline with strength counts; commit it.
- [ ] **Step 6: Commit** — `feat(gate): fail when tests are weakened`.

### Task 2: `gate --repeat N` for intermittent failures

**Files:**
- Modify: `tools/rust-guardrails/src/cli.rs` (`Opts.repeat: usize`, default `1`; flag `--repeat N`, `N >= 1`, gate only; usage text)
- Modify: `tools/rust-guardrails/src/gate/mod.rs` (`test`, new `fn repeated(runs: &[Vec<String>], n: usize) -> Vec<String>`)
- Test: inline in `gate/mod.rs`; `tests/gate.rs` (build-backed, `#[ignore]`)

**Interfaces:**
- Consumes: `failed_tests(stdout: &str) -> Vec<String>` (names with panic location).
- Produces: `repeated(runs, n)` → one line per failing test name, `"{name} — failed {k} of {n} runs (intermittent)"` when `k < n`, `"{name} — failed {n} of {n} runs"` otherwise, sorted by name.

- [ ] **Step 1: Failing tests** — `repeat_reports_intermittent_and_constant_failures`: runs `[["a"], [], ["a","b"]]`, `n = 3` → `["a — failed 2 of 3 runs (intermittent)", "b — failed 1 of 3 runs (intermittent)"]`; `[["c"],["c"]]`, `n = 2` → `["c — failed 2 of 2 runs"]`. CLI: `--repeat 0` is rejected with `--repeat needs a positive number`. `#[ignore]` integration `repeat_catches_a_flaky_test`: a temp crate whose test increments a counter file at `concat!(env!("CARGO_MANIFEST_DIR"), "/runs")` and fails on odd counts; `gate --repeat 3 --skip fmt,clippy` → `FAIL  test` with `(intermittent)`.
- [ ] **Step 2: Run, expect FAIL** (function missing).
- [ ] **Step 3: Implement** — `test` runs `cargo test` `o.repeat` times, stops early only on a build failure (report as today), collects `failed_tests` per run; pass summary `"{passed} passed in each of {n} runs"` when `n > 1`. Thread `o.repeat` through `cargo_check` (add the parameter to `test`).
- [ ] **Step 4: Run** unit tests and `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked -- --ignored repeat`: PASS.
- [ ] **Step 5: Docs** — README gate section and `references/verification.md`: "fixed" for a flaky or concurrency failure means `--repeat N` clean runs; a regression reopens the same issue.
- [ ] **Step 6: Commit** — `feat(gate): --repeat N for intermittent test failures`.

### Task 3: `port-sync` keeps the original and the port in step

**Files:**
- Modify: `tools/rust-guardrails/src/gate/integrity.rs` (extract `pub fn changed_files(o: &Opts) -> Result<BTreeSet<String>, String>` from `write_scope_check`; add `pub fn port_sync_check(o: &Opts) -> Option<Check>`)
- Modify: `tools/rust-guardrails/src/cli.rs` (`Opts.original`, `Opts.port`: `Vec<String>`; flags `--original GLOB`, `--port GLOB`, gate only), `src/config.rs` (keys `gate.original`, `gate.port`: string arrays), `src/gate/mod.rs` (push the check after `write-scope`)
- Modify: `templates/rust-rails.toml`, README gate table
- Test: `tests/gate.rs`

**Interfaces:**
- Consumes: the `git(root, args)` helper in `integrity.rs`.
- Produces: check id `port-sync`, shown only when both `original` and `port` are non-empty. Fails when a changed file matches `original`, none matches `port`, and no commit in `<base>..HEAD` carries a trailer line `Port-Sync-Exempt: <reason>` with a non-empty reason.

- [ ] **Step 1: Failing tests** (git repo in a temp project, as in `changes_outside_the_write_scope_fail_and_the_committed_baseline_counts`): `original_change_without_port_change_fails` → `FAIL  port-sync` listing `py/app.py: changed without a change under gate.port`; `changing_both_passes`; `exempt_commit_passes` (commit message body `Port-Sync-Exempt: comment-only change`, run with `--base HEAD~1`); `uncommitted_original_change_explains_the_exemption` → fix line contains `commit with a \`Port-Sync-Exempt: <why>\` trailer and rerun with --base`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** `changed_files` (same exemptions as today) and `port_sync_check`; trailers from `git log --format=%B <base>..HEAD`.
- [ ] **Step 4: Run** `--test gate`; `write-scope` tests still PASS.
- [ ] **Step 5: Docs** — `references/parity.md` ("Keep the original and the port in step"; for rust-anything ports use `rust-anything map`), template `[gate]` keys, README row.
- [ ] **Step 6: Commit** — `feat(gate): port-sync check for ports in progress`.

### Task 4: Match rate and stage checkpoints in the differential test

**Files:**
- Modify: `examples/differential-parity/src/lib.rs` (add `pub fn words(title: &str) -> Vec<String>`, `pub fn lower(words: &[String]) -> Vec<String>`, `pub fn slug(words: &[String]) -> String`, `pub fn slugify(title: &str) -> String`)
- Modify: `examples/differential-parity/cases.jsonl` (three `slugify` cases with staged outcomes; every title contains capitals, e.g. `"Hello World"`)
- Modify: `examples/differential-parity/tests/differential.rs` (`compare` returns `Comparison`; `call` wires `slugify`)

**Interfaces:**
- Produces: `struct Comparison { checked: usize, matched: usize, known: usize, problems: Vec<String> }`; `fn compare(cases: &str, known_diffs: &str, call: impl Fn(&str, &[Value]) -> Value, redact: bool) -> Comparison` (`redact` used in Task 5; pass `false` here).
- Staged outcome shape: `{"ok": {"1-words": [..], "2-lower": [..], "3-slug": ".."}}`; stage keys sort in pipeline order, so `first_difference` names the first divergent stage.

- [ ] **Step 1: Failing tests** — `first_divergent_stage_is_named`: a `call` whose `lower` keeps case gives a problem starting `"3 case(s): slugify at $.ok.2-lower: "`; `match_rate_is_reported`: `rust_matches_the_original_except_known_diffs` asserts `matched + known == checked` and the failure message starts with `"{matched}/{checked} cases match"`.
- [ ] **Step 2: Run** `cargo test --manifest-path examples/differential-parity/Cargo.toml --locked`: FAIL.
- [ ] **Step 3: Implement** the staged functions and `Comparison`; existing tests adapt to `.problems`.
- [ ] **Step 4: Run** fmt, Clippy `-D warnings`, tests: PASS. Red check by hand: break `lower`, confirm the message names `2-lower`, restore.
- [ ] **Step 5: Docs** — `references/parity.md`: report the match rate as a metric, not only pass/fail (tests can pass while real inputs differ); stage checkpoints. Example README.
- [ ] **Step 6: Commit** — `feat(example): match rate and stage checkpoints`.

### Task 5: Redacted fingerprints for private data

**Files:**
- Modify: `examples/differential-parity/tests/differential.rs`

**Interfaces:**
- Consumes: `compare(.., redact: bool)` from Task 4.
- Produces: with `redact`, each problem shows `fn`, case line, JSON path, kind, and per value `len {n} hash {16 hex}` (FNV-1a of the JSON text) instead of values; the test reads `PARITY_REDACT=1` to choose.

- [ ] **Step 1: Failing test** — `redacted_output_has_no_values`: a mismatch on `count_words("secret value")` with `redact = true` yields a problem containing `count_words at $.ok: number` and `len ` and not containing `secret`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** `fn fingerprint(v: &Value) -> String` and route every value shown in problems through it when `redact`.
- [ ] **Step 4: Run** fmt, Clippy, tests: PASS.
- [ ] **Step 5: Docs** — parity.md: share failing diffs as fingerprints; group by fingerprint and report only new kinds. Example README.
- [ ] **Step 6: Commit** — `feat(example): redacted difference fingerprints`.

### Task 6: Compare at equal configuration (documentation)

**Files:**
- Modify: `references/parity.md`, `references/verification.md`, `examples/differential-parity/README.md`

- [ ] **Step 1: Write** — each comparison and each known difference records its feature/cfg set (optional `"cfg"` field in `known-diffs.jsonl`, e.g. `"cfg": "default"`); compare like with like; for Cargo features use `cargo hack --each-feature` or `--feature-powerset --depth 2` when installed, and `rust-guardrails gate --cargo-arg --features=x` for one combination; never all combinations by default.
- [ ] **Step 2: Check** that the gate's `known-diffs` check accepts an entry with an extra `"cfg"` field (add to `known_diffs_need_a_reason_and_new_ones_are_named` one valid entry with `"cfg"`), run `--test gate`: PASS.
- [ ] **Step 3: Link check** — `perl <scratchpad>/links.pl $(git ls-files '*.md')` reports 0 problems (recreate the checker from the 2026-11-28 session if the scratchpad was cleared: it resolves relative links and GitHub heading slugs).
- [ ] **Step 4: Commit** — `docs: compare differences at equal configuration`.

### Task 7: Detect fast-anything ports and leave their generated glue to them

**Files:**
- Modify: `tools/rust-guardrails/src/scan/mod.rs`
- Test: inline in `scan/mod.rs`; `tests/gate.rs`

**Interfaces:**
- Produces: `pub fn is_fast_anything_port(dir: &Path) -> bool` — `dir/Cargo.toml` exists, `dir.parent()` is named `ports` and its parent `.fast`. `pub fn extension_crate(dir: &Path) -> bool` — any crate (either tool's, or hand-written) whose `Cargo.toml` depends on `pyo3` with `extension-module`, or on `napi`. `pub fn generated_bindings(manifests: &[PathBuf]) -> BTreeSet<PathBuf>` replaces the call sites of `rust_anything_generated`: rust-anything's list plus, for a fast-anything port that has `src/port.rs`, its `src/lib.rs` (generated glue). `ScanResult.generated_skipped` keeps its meaning; the scope note reads `N generated binding file(s) skipped (left to rust-anything gate / fast-anything verify)`.

- [ ] **Step 1: Failing tests** — `fast_anything_glue_is_left_to_it`: temp project with `.fast/ports/demo/{Cargo.toml, src/lib.rs (unwrap in a Result fn), src/port.rs (clean)}` → `gate --skip fmt,clippy,test` passes and `source` mentions `1 generated binding file(s)`; `python_ports_are_checked`: same without `src/port.rs` (Python: `lib.rs` is the port) → `FAIL  panic-in-result-fn` at `.fast/ports/demo/src/lib.rs`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** the three functions; update callers in `scan::run` and `gate::count_tests`.
- [ ] **Step 4: Run** `--test gate` and unit tests; rust-anything tests still PASS.
- [ ] **Step 5: Commit** — `feat: leave fast-anything generated glue to fast-anything`.

### Task 8: `test` in extension crates of either tool

Both tools build Python and Node ports as extension modules (`pyo3` with `extension-module`, or `napi`): rust-anything as `cdylib` + `rlib`, fast-anything as `cdylib` only. Whether `cargo test` links such a crate depends on the platform and crate type, so the gate must not assume it: it runs the tests and classifies a link failure.

**Files:**
- Modify: `tools/rust-guardrails/src/gate/mod.rs` (`test`, `cargo_check`)
- Test: inline in `gate/mod.rs`; `tests/gate.rs`

**Interfaces:**
- Consumes: `scan::is_rust_anything_bridge`, `scan::is_fast_anything_port`, `scan::extension_crate` (Task 7).
- Produces: `fn extension_link_failure(stderr: &str) -> bool`: true for linker output naming Python or Node symbols (`undefined reference to` / `undefined symbol:` / `unresolved external symbol` followed by `Py`, `__imp_Py` or `napi_`; `Undefined symbols for architecture` followed by `_Py` or `_napi_`). In an extension crate whose test build fails that way, the project is skipped with reason `extension module: cargo test cannot link it here; <tool command> is the proof` (`fast-anything verify <id>` or `rust-anything gate <crate>`). Any other failure, and every failure in a non-extension crate, stays `FAIL`. The `test` check is `skip` when every project was skipped this way; otherwise it reflects the others and the summary appends `; N extension crate(s) left to their tool`. A native-glue fast-anything port (`src/port.rs`) with `0 tests ran` gets the hint: add a unit test in `src/port.rs` for an edge case you reasoned about; `fast-anything verify <id>` replays the recorded calls.

- [ ] **Step 1: Probe once** (record the result in the commit message): in a scratch crate with `pyo3 = { version = "0.30", features = ["extension-module", "abi3-py39"] }` and one pure test, run `cargo test` as `cdylib` and as `cdylib` + `rlib`. This needs network access to fetch pyo3 and a Python install: ask the user first. The classifier is correct either way; the probe only tells the docs which case is common.
- [ ] **Step 2: Failing tests**: `extension_link_failures_are_recognised` returns true for a Linux sample (`undefined reference to` + `PyLong_FromLong`), a Windows one (`error LNK2019: unresolved external symbol __imp_PyUnicode_FromStringAndSize`), a macOS one (`Undefined symbols for architecture arm64:` then `"_PyErr_SetString"`) and a napi one (`undefined symbol: napi_create_string_utf8`); false for `error[E0425]: cannot find value` and for `test tests::a ... FAILED`. Unit test for the native-glue hint text.
- [ ] **Step 3: Run, expect FAIL.**
- [ ] **Step 4: Implement** the classifier and the per-project decision in `cargo_check("test", ..)`.
- [ ] **Step 5: Run** unit tests and `--test gate`: PASS.
- [ ] **Step 6: Commit**: `feat(gate): extension crates that cannot link their tests`.

### Task 9: fast-anything recordings feed `recorded-literals` and `error-tests`

**Files:**
- Modify: `tools/rust-guardrails/src/gate/integrity.rs` (`Expectations::add_cases`), `src/gate/mod.rs` (`count_tests`)
- Test: inline in `integrity.rs`; `tests/gate.rs`

**Interfaces:**
- Consumes: `scan::is_fast_anything_port`.
- Produces: `add_cases` reads results from `"ok"` or `"result"` and error texts from `"error"` or `"raises"`. `count_tests` also reads `<port>/recordings.jsonl` of every fast-anything port directly by path (fast-anything git-ignores `*.jsonl`, so the Git inventory never lists it). Recordings are **not** added to `fixtures`: `fast-anything port` re-records them and its held-out calls already catch edits.

- [ ] **Step 1: Failing tests** — `fast_anything_recordings_are_expectations`: `add_cases("{\"args\":[1],\"result\":\"a long answer\"}\n{\"args\":[2],\"raises\":\"ValueError: empty\"}")` puts `sa long answer` in `results` and `ValueError: empty` in `strings`; integration `hardcoded_answers_to_recorded_calls_fail`: a port returning three recorded `result` strings → `FAIL  recorded-literals`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `--test gate` and unit tests: PASS.
- [ ] **Step 5: Commit** — `feat(gate): read fast-anything recordings as expected results`.

### Task 10: `port-overlap`: one function, one porting tool

**Files:**
- Create: `tools/rust-guardrails/src/gate/tools.rs` (cross-tool state; `mod tools;` in `gate/mod.rs`)
- Modify: `tools/rust-guardrails/src/gate/mod.rs` (push the checks after `known-diffs`)
- Test: inline in `tools.rs`; `tests/gate.rs`

**Interfaces:**
- Consumes: `project_rules::repo_of(dir: &Path) -> PathBuf` (resolves a bridge crate to its original repository), `scan::is_rust_anything_bridge`.
- Produces:
  - `pub struct PortedFn { tool: &'static str, file: String, func: String, crate_dir: String, enabled: bool }`, with `file` relative to the repository root.
  - `pub fn rust_anything_ports(root: &Path, manifests: &[PathBuf]) -> Vec<PortedFn>`: from each bridge crate's `rust-anything.json`, `root` joined with each `exports[].file`, and `exports[].name`; `enabled` when the original file contains a `>>> rust-anything:` marker line.
  - `pub fn fast_anything_ports(root: &Path) -> Vec<PortedFn>`: from every `.fast/state.json` under the root (read by path: fast-anything git-ignores parts of `.fast/`), `ports.*.file`, `func` (last segment of a qualified name), `crate_dir`, `enabled`.
  - `pub fn overlap_check(ra: &[PortedFn], fa: &[PortedFn]) -> Option<Check>`: `None` unless both tools have ports. For the same `file` and `func` in both: `FAIL` when both are enabled (two swaps of one function), with the fix `keep one: fast-anything disable <id>, or rust-anything disable <crate>`; otherwise `pass` with the note `<file>:<func> ported by both; only <tool> is enabled` (a function moving from one tool to the other).
  - `pub fn stale_fast_ports(root: &Path) -> Option<Check>`, check id `fast-anything-sync`: `FAIL` when a port's recorded `sources` text is no longer found verbatim in its file, with the fix `the original changed: fast-anything port <id> re-records it, then fast-anything verify <id>`. rust-anything detects its own staleness (`rust-anything map`, its stale-recording gate check), so this covers fast-anything only.

- [ ] **Step 1: Failing tests**: unit `double_swap_fails`, `moving_between_tools_is_a_note`, `no_overlap_without_both_tools` on in-memory `PortedFn` lists; `state_json_is_read` on a fixture string with one enabled port (`"file": "src/textkit/words.py", "func": "slugify", "enabled": true`). Integration `same_function_swapped_by_both_tools_fails`: temp repository with `rust/textkit-rs/rust-anything.json` exporting `slugify` from `src/textkit/words.py`, that file containing a `>>> rust-anything:` line, and `.fast/state.json` with an enabled port of the same function: `FAIL  port-overlap` naming both crates. `edited_original_marks_the_fast_port_stale`: remove the recorded source text from the file: `FAIL  fast-anything-sync`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** `tools.rs`, parsing with `crate::json`. An unreadable or malformed state file is a `FAIL` naming the file, never a silent pass.
- [ ] **Step 4: Run** unit tests and `--test gate`: PASS.
- [ ] **Step 5: Commit**: `feat(gate): stop two tools from swapping the same function`.

### Task 11: Skill text for using the three together

**Files:**
- Modify: `SKILL.md`, `templates/AGENTS.snippet.md`, `templates/always-on-agent-rule.md`, `README.md` (replace "Using it with rust-anything" by "Using it with rust-anything and fast-anything"), `references/parity.md`, `references/performance.md`, `policies/source-scope.md`, `tools/rust-guardrails/AGENTS.md`

- [ ] **Step 1: Write**
  - SKILL.md, one paragraph for fast-anything in the style of the rust-anything one: its loop governs inside `.fast/ports/<id>/`; read `TASK.md`; write only `src/lib.rs` (Python, Node/TS) or `src/port.rs`; keep function and module names; never edit recordings or the original function; enable only after `fast-anything verify` passes; read `rust/RULES.md` before writing, as for every change; done means `fast-anything verify <id>` and `rust-guardrails gate .fast/ports/<id>` both pass.
  - SKILL.md, one sentence on choosing: one hot pure function swapped in place, fast-anything; a unit, module, batch or whole app, or intended differences, rust-anything; never both for one function.
  - README section: the ownership table from this plan's Architecture; what the gate skips for each tool; the `test` rule of Task 8; `port-overlap` and `fast-anything-sync`; the `write-scope` note (both tools' `enable` edits the original module: include those files in `gate.write_scope`, or gate before enabling).
  - parity.md, "Moving a function from fast-anything to rust-anything": `fast-anything disable <id>`; `rust-anything bridge` the unit; start `src/port.rs` from the verified `.fast/ports/<id>/src`; turn the fast recordings into rust-anything inputs (one `{"fn": "<func>", "args": ...}` line per line of `recordings.jsonl`) for `rust-anything record --inputs`; `diff` must pass before `rust-anything enable`.
  - performance.md: skip functions under 2% of the run (Amdahl); `fast-anything bench`/`report` and `rust-anything bench` numbers are the measured before and after for the handoff's `Perf` line.
  - Templates: one sentence each, as for rust-anything. Tool AGENTS.md: keep the detection rules in sync with fast-anything's `src/state.rs`/`src/native.rs` and rust-anything's `src/gate.rs`/`src/enable.rs`.
- [ ] **Step 2: Size check**: SKILL.md grows by at most ~0.8 KB.
- [ ] **Step 3: Link check** (as in Task 6): 0 problems.
- [ ] **Step 4: Commit**: `docs: use rust-anything and fast-anything together with this skill`.

### Task 12: End-to-end verification, three tools in one repository

- [ ] **Step 1: Joint fixture test** in `tests/gate.rs`, `three_tools_in_one_repository`: a temp Git repository with `crates/core/` (normal crate, one test), `rust/textkit-rs/` (rust-anything bridge: `rust-anything.json`, generated `src/lib.rs` and `src/pyconv.rs`, clean `src/port.rs`), `.fast/ports/fuzzy/` (fast-anything native port: glue `src/lib.rs`, clean `src/port.rs`) with `.fast/state.json`, and `rust/RULES.md` with one rule. `gate . --skip fmt,clippy,test` from the root: `gate: PASS`, `source` reports the generated files left to each tool, the rules reminder is printed, `port-overlap` passes. Then make both tools swap the same function: `FAIL  port-overlap`.
- [ ] **Step 2:** From the repository root: `cargo fmt --check`, both Clippy runs, `cargo test` default and `--no-default-features`, `cargo test -- --ignored` for the tool; `cargo test`, fmt and Clippy for `examples/differential-parity`. All PASS, with counts recorded.
- [ ] **Step 3:** `rust-guardrails gate tools/rust-guardrails` passes; commit the refreshed baseline if it changed.
- [ ] **Step 4: Compatibility runs**, read-only, in the scratchpad: our gate's source checks over rust-anything's eight `demo/fixtures` (all PASS, as on 2026-11-28) and over synthetic `.fast/ports/<id>` crates built from fast-anything's `examples/*/reference/*.rs` (Python/TS `lib.rs` as the port; the others as `src/port.rs` with a stub glue `lib.rs`). Expect no `FAIL` on the reference ports; investigate any before shipping.
- [ ] **Step 5:** `git diff --check`; scan changed files for invisible characters (`\xc2\xa0`, `\xe2\x80\x8b`, `\xe2\x80\x8d`).
- [ ] **Step 6:** Add a `docs/pitfalls.md` entry for any mistake made while executing this plan.
- [ ] **Step 7:** Ask the user whether to bump the skill version (now 1.3.1) and the auditor version (now 1.2.1; a change also updates `Cargo.lock`), and whether to push.
