# Validation history

Validation recorded for earlier releases, moved from the README. Current evidence comes from CI (see the verification commands in [AGENTS.md](../AGENTS.md#verification-commands)) and from the auditor passing its own `gate`.

## Validation performed for 1.3.1 / auditor 1.2.1

The [documentation/cfg regression](evaluations/2026-11-16-projecttelemetrygui-documentation-cfg.md) repeats the installed/new comparison on 534 unchanged application hashes. The same 369 files yield 282 documentation signals reclassified from high to medium and one test-only statement excluded: 1,359 → 1,358 total signals. `--include-tests` restores that statement. Zero syntactic high signals does not repair the actual defects found by manual review. Local verification: 146 default/opt-in tests, 94 core tests (4 ignored), strict Clippy for both variants and formatting pass.

## Historical validation for 1.3.0 / auditor 1.2.0

The [real-project regression](evaluations/2026-11-16-projecttelemetrygui-precision.md) compares old/new binaries on 534 unchanged application source/manifest/lock hashes. Automatic report noise falls from 4,491 to 1,359 signals, chiefly by excluding ignored copies. Equal maintained scope removes nine test-only findings (1,342 → 1,333 syntactic signals), retains four comment findings as unverified review evidence and discovers ten Cargo projects. Nine dependency graphs resolve frozen; one is explicitly workspace-only offline. Additional metadata contributes 26 separate signals.

Final local checks: **137 default tests**, **93 core tests** (4 intentionally ignored), both strict Clippy variants, rustfmt, SARIF schema, baseline/negative controls and skill validation pass. The independent final review verifies production bin/build-script retention as well as test-only exclusion. These are precision and verification results, not an application soundness/performance certificate.

## Historical validation for 1.2.0 / auditor 1.1.0

Validated locally on Windows with Rust 1.96.0. Default tests including opt-in Clippy integrations: **95 passed** (54 unit, 11 baseline, 16 legacy/report CLI, 5 config, 9 security/verification). Dependency-free build: **70 passed, 4 ignored**; specialized AST/build-backed cases were checked in the default run. Counts include the shared JSON helper's tests in integration test binaries.

Both feature variants pass strict Clippy and formatting. The two executable ownership/typestate examples pass. `quick_validate.py`, local Markdown reference checks and workflow/template YAML parsing pass. Baseline and configured reports pass the official OASIS SARIF 2.1.0 JSON schema using PowerShell `Test-Json`. [Validation details](continuous-quality-validation.md) record commands, review fixes and limits; [behavioral evaluation](evaluations/2026-11-16-continuous-quality.md) is explicitly a non-blind tabletop application.

## Historical validation performed for 1.0.0

Run on Windows 11 with Rust 1.96.0 and clippy 0.1.96:

- `cargo test -- --include-ignored`: 39 unit + 14 CLI tests pass. These include two real `cargo clippy` runs: the fixture project, and a lockfile-less `#![deny(warnings)]` project that checks no `Cargo.lock` is created and no blocker is reported. `cargo test --no-default-features`: 25 unit + 9 CLI tests pass; 3 AST-only CLI tests are ignored there by design.
- `cargo clippy --all-targets -- -D warnings` is clean with default features and with `--no-default-features`. `cargo fmt --check` is clean.
- An independent review (fresh context) found 12 classes of defect. All are fixed and each has a regression test: a policy breach (deny-lint → blocker), `Cargo.lock` creation, wrong workspace-member paths, stack overflow on generated code, silent benchmark typos, blockers truncated from the plan, and several AST context false positives and negatives.
- No parse fallbacks on tokio 1.52 (335 source files plus 212 test files skipped, 0.5 s warm), syn 3.0, hashbrown 0.17 or serde 1.0. Long expression chains (3,000 terms) are handled because the scan runs on a 512 MiB-reserved stack.
- False-positive check: on this tool's own source, the pre-1.0 v4 scanner reported 225 candidates, including 5 `unsafe_keyword` hits that were string literals. 1.0.0 reports no safety findings (the crate has no `unsafe`).
- `cargo-llvm-lines` was **not installed** here. Its parser is tested against saved output only.

