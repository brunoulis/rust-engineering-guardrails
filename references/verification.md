# Verification and repo-level guardrails

For specialized verification, first use [verification intelligence](verification-intelligence.md) to connect changed risks to techniques, prerequisites and remaining uncertainty. Use [security and supply-chain policy](../policies/security-supply-chain.md) for audit/deny/vet and untrusted inputs; [continuous refactoring](../policies/continuous-refactoring.md) for baseline gates. Report recommendations as not_run until actually executed.

## Basic gates

Run only commands applicable to the repository, and report which actually ran:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --release --timings
```

Caveats: `--all-features` may be impossible when mutually exclusive features or target constraints exist; choose valid feature combinations. `-D warnings` is strict and may surface existing debt; don't silently disable it or claim success. `cargo build --timings` is optional and for compile-time analysis. Test performance in release mode with representative inputs.

### Build speed, memory, and disk-cache hygiene

- **Fast iteration (`cargo check` / `cargo clippy` before `cargo build`):** during edit-compile loops, prefer scoped `cargo check -p <pkg> --all-targets` or `cargo clippy -p <pkg> --all-targets` over `cargo build` to validate types, borrows, and lints without emitting heavy binaries or paying link cost. Reserve `cargo build` and `cargo test` for executing tests, running binaries, or final verification.
- **Lightweight dev debuginfo (`[profile.dev]`):** when creating a new project—or when disk bloat or slow dev links are an explicit concern (never edit an existing project's `Cargo.toml` silently during unrelated work or read-only audits)—suggest trimming full dev debuginfo to cut `target/` size and disk I/O:
  ```toml
  [profile.dev]
  debug = "line-tables-only" # Keeps file:line in backtraces at a fraction of full debuginfo; use `debug = 0` when neither debugger symbols nor line numbers are needed
  ```
  When full debugger inspection (`lldb`/`gdb`) is needed only for local crates, `[profile.dev.package."*"]` with `debug = 0` strips dependency debuginfo while preserving local symbols. Note that `debug = 0` omits line numbers from panic backtraces and rich debugger variables.
- **Opt-in global build cache and fast linkers (`~/.cargo/config.toml`):** when the user asks to speed up builds or share dependency compilation across repositories/worktrees, suggest machine-level configuration **without assuming tools are installed or editing `~/.cargo/config.toml` automatically**:
  - **`sccache` (`rustc-wrapper = "sccache"`):** shares compiled dependency artifacts across projects and worktrees. Trade-off: `sccache` does not cache Cargo incremental compilation (`CARGO_INCREMENTAL=1`), so it pays off most with `CARGO_INCREMENTAL=0`, CI, worktrees, or repeated dependency builds across repositories.
  - **Fast linkers by OS:** recommend `mold` (or `lld` / `rust-lld`) on **Linux** and `lld-link` (`lld`) on **Windows (MSVC)**. On **macOS**, keep Apple's modern native `ld` (Xcode 15+) by default rather than forcing `ld64.lld`, which can hit SDK, framework, or code-signing issues.
  ```toml
  # Optional user-level ~/.cargo/config.toml (verify tools are installed first)
  [build]
  rustc-wrapper = "sccache"

  [target.x86_64-unknown-linux-gnu]
  linker = "clang"
  rustflags = ["-C", "link-arg=-fuse-ld=mold"]
  ```
- **Low-RAM execution:** on machines with <= 8 GB total or < 2 GB free RAM, run Cargo commands sequentially (never concurrently), pass `--low-memory` (or `--jobs N`) to `rust-guardrails report` / `gate`, or launch through `scripts/run-guardrails.sh` / `scripts/run-guardrails.ps1` (which set `CARGO_BUILD_JOBS`, `RUST_TEST_THREADS`, `CARGO_INCREMENTAL=0` and enforce RAM/disk guards).
- **Safe cache maintenance (avoid manual `rm -rf target/`):** Cargo `target/` directories can grow to 100–300 GB across workspaces because Cargo never removes stale artifact hashes in `target/*/deps/` and `target/*/build/` after toolchain, feature, or `Cargo.lock` updates, and each repo/worktree keeps its own copy. Avoid manually deleting active `target/` folders (which wipes warm caches); outside read-only audits, prefer the bundled zero-dependency cleaner `scripts/clean-cache.sh [ROOT] --sweep` (14-day retention + 25 GB LRU budget, keeping active projects warm while pruning stale hashes in active `target/` dirs and deleting inactive/oldest `target/` dirs). Add `--include-cargo-cache` to also clean stale `$CARGO_HOME/registry/src` and `git/checkouts` (never touches `bin/` or credentials). Supports `--dry-run`, `--older-than-days <N>`, `--budget-gb <G>`, `--if-over-mb <MB>`, and `--all`, and only removes `target/` beside a `Cargo.toml` (Windows: `scripts/clean-cache.ps1`). When the user already uses ecosystem CLI tools instead, `cargo sweep --time 30` (stale `target/` artifacts) and `cargo cache -a` (global `$CARGO_HOME` caches) are equivalent opt-in alternatives—do not assume they are installed.

## Verification matrix

Attribute each result to the contract and actual selection, using this documentary matrix in the [handoff](agent-workflow.md#standard-deliverable) or [refactor record](../templates/refactor-plan.md). It requires no new auditor fields.

| Contract/scenario | Dimension (built / tested / integration / release) | Package/test kind, valid features/cfg, target/profile/runtime and artifact identity | Exact command/job | Selected / executed / passed / failed / skipped / disabled | Result (PASS/FAIL/UNVERIFIED/N/A), reason | Evidence location, date and candidate freshness |
| --- | --- | --- | --- | --- | --- | --- |
| | | | | | | |

- Record workspace member/package, unit/integration/doc/ignored test selection, default/no-default/explicit feature set, relevant cfg, target triple, toolchain/MSRV, profile, actual execution host/runtime and artifact identity as applicable. Exercise valid supported combinations; `--all-features` does not replace incompatible combinations or supported feature-off paths. Cross-compiling proves a build only, never execution on that target. Cover feature combinations selectively: `cargo hack --each-feature` or `--feature-powerset --depth 2` when installed, or one chosen set with `rust-guardrails gate --cargo-arg --features=x` (repeatable; forwarded to clippy and test); never every combination by default.
- Inspect runner summaries as well as exit status. Zero selected/executed, all ignored/skipped/disabled, unavailable tests, or stale logs leave the behavioral contract **UNVERIFIED**, even with exit zero. Preserve an actual runner failure as **FAIL** and report its separate verification gap. Counts unavailable from the runner stay unknown; non-test rows use N/A. Filtered-out tests are not executed, and listing tests alone is inventory evidence.
- Tie logs to base/candidate revision or dirty diff identity, command/job, configuration, artifact and date. Reuse evidence only when the relevant code and selection remain unchanged and that relationship is established. Prior green output alone is not candidate evidence. A current nonempty passing selection verifies only the contracts it actually exercises; record partial coverage and outstanding required checks.
- For bugfixes, identify the same regression failing before and passing after, with both identities; if unsafe/unavailable, record why and the limit. Characterization and new-feature checks state their own objective. An unchanged signature does not verify semantics, encoding, serialization, generated code or real consumer compatibility.
- Keep built, tested, integration and release claims separate. Debug tests do not establish a different release artifact's behavior; release remains UNVERIFIED until applicable release checks actually run and its identity/configuration match. An inaccessible consumer remains UNVERIFIED; use justified N/A only when no such contract applies. Auditor recommendations marked not_run are plans, never executed results.

Example assessment: `cargo test -p service missing_cancel_case` exits zero and reports zero executed; cancellation is UNVERIFIED. A default-feature test pass cannot verify a changed `#[cfg(feature = "retry")]` branch when `retry` is off, nor prove supported `--no-default-features` behavior. Obtain the relevant nonempty selection and runtime evidence rather than widening claims from the command exit.

Useful optional tools (do not assume installed): `cargo nextest`, `cargo llvm-cov`, `cargo deny`, `cargo audit`, `cargo machete`, `cargo bloat`, `cargo flamegraph`, `cargo miri`, `cargo fuzz` (libFuzzer), `proptest` (property tests), `cargo-mutants` (mutation testing), `dhat`/`dhat-rs` (heap traces), `turmoil` (simulated async networks), `kani` (bounded model checking), and Loom (concurrency model tests). Miri and some tools need compatible toolchains or dependencies. Pick one that tests the claim, not a kitchen sink by default.

## Clippy policy

- Default CI: `cargo clippy --workspace --all-targets ... -- -D warnings` on the toolchain pinned by the repo.
- Add selected lints (`clippy::unwrap_used`, `clippy::expect_used`, `clippy::clone_on_ref_ptr`, `clippy::large_enum_variant`, etc.) only where their trade-offs match project needs.
- **Never turn on all `clippy::restriction` indiscriminately**; the official docs warn that restrictions can contradict each other or reject reasonable code.
- `clippy.toml` may configure `disallowed-methods` and `disallowed-types`, but indiscriminately disallowing `.clone()`/`Arc`/`mem::take` is unsound policy; target concrete risky APIs and contexts.
- For a deliberate exception use a narrowly scoped `#[expect(lint, reason = "...")]` where project conventions permit: unlike `#[allow]`, it warns (`unfulfilled_lint_expectations`) once the exception is no longer needed. It requires Rust 1.81; on an older project MSRV use `#[allow(...)]` with a comment.

## Required regression cases

- Ownership: mutation affects the original state (not a throwaway clone), no hidden invalid temporary state.
- Hot path: representative data sizes and baseline end-to-end throughput, not only unit microbenchmarks.
- Concurrency: bounded workers and queues, cancellations, lock order and shutdown; inspect observable event order. For a flaky or concurrency failure, "fixed" means `rust-guardrails gate --repeat N` passes N clean runs; a regression reopens the same issue.
- Port: golden fixtures and differential verification; check architecture and endian where relevant.
- FFI/unsafe: every unsafe block has `SAFETY` reasoning; dedicated review and appropriate sanitizer/Miri/fuzz checks.
- API: error mapping, public signatures, compatibility, and any schema/protocol changes.
- Native UI, when applicable: small-surface containment, option/font/DPI combinations, requested versus effective bounds, stable auto fonts, actual backend/variant renders and final host artifact identity. Follow [native-layout.md](native-layout.md); deliberate canvases need their own overflow policy.

## CI philosophy

Static candidate scanning is advisory. Gate *actual* build errors, violations of agreed correctness/invariants, and reliable performance regressions only when the environment is controlled. Avoid hard-gating on `clone` counts, file length, or unmeasured metrics. `templates/ci-rust.yml` is an opt-in example.

## Specific gate for code-quality refactors

For an existing-code refactor, do not rely only on green Clippy. Require an explicit quality objective; characterization tests for high-risk flows; a small local change before an architecture rewrite; verification of API/errors/serialization/event ordering; and measured perf only when speed is claimed. See `references/refactoring.md` and `templates/refactor-plan.md`. `cargo fix` or a rust-analyzer assist can be useful but is never a substitute for review and tests.

## Generated contracts and data freshness

When generated contracts/data or their inputs change, identify the authoritative input and its revision/hash, the effective generator version/configuration, the existing command, the owned output scope and real consumers. Assess whether generation is useful; a small clear hand-maintained definition need not acquire a generator. Edit the authority, regenerate affected outputs and review the semantic diff. A generated file's hash or a successful build alone does not prove regeneration occurred.

For Rust, include build.rs inputs, macros/templates, schema/data tables, generated bindings and relevant target/features. Review generator/build-script effects before execution; audit mode remains read-only. Stage regeneration when user changes or nondeterministic metadata make an in-place comparison unsafe.

Use the existing generator and compare its owned output tree, including new/deleted/untracked files; tracked-only git diff is insufficient for new output. Record actual command/exit and selected output scope. Zero selection or missing generation is UNVERIFIED; an independent consumer/known-value check is still needed after a fresh rebuild. Keep named semantic constants manual when they are the authority.

Inspect effective workspace/member lints and scoped overrides on the pinned toolchain. Strict project gates and justified local exceptions can coexist; do not copy another repository's panic/clone policy or turn a lint into a confirmed safety defect. Reuse [verification intelligence](verification-intelligence.md) for independent oracles and appropriate sensitivity checks.

For a post hoc correction to an evaluator/benchmark expectation, retain the original raw evidence, identify the contract-based reason and changed check, and label revised results separately. Re-evaluate the unchanged candidates when reporting adjusted experiment metrics; do not silently replace the original outcome.
