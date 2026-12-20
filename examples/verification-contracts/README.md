# Independent verification contracts

This crate isolates `loom` 0.7.2 and `proptest` 1.9.0 with exact direct versions and a committed `Cargo.lock`. The auditor's dependencies remain unchanged. These are small teaching subjects, not models of every program audited by the skill.

## Commands

From the skill root:

```powershell
cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked
cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked --no-default-features --features loom --test loom
cargo run --manifest-path examples/verification-contracts/Cargo.toml --locked --release --no-default-features --bin allocations
cargo clippy --manifest-path examples/verification-contracts/Cargo.toml --locked --all-features --all-targets -- -D warnings
# Requires the compatible pinned nightly and its Miri component; no auto-install:
cargo +nightly-2026-06-01 miri test --manifest-path examples/verification-contracts/Cargo.toml --locked --no-default-features --test ownership
```

## Verification layers

| Layer | Scope & parameters | Limits |
| --- | --- | --- |
| Stable tests | Two ownership cases and two property/boundary cases: 256 bounded vectors (0–64 `u32` values), checked `u32` accumulation vs independent `u64` arithmetic and fallible conversion. Checked-in regression seed shrinks the broken implementation to `[1]`. | Seed replay supplements random cases. |
| Loom (`--features loom`) | Executes the same `PermitPool` algorithm with Loom atomics: 2 workers, 1 permit, max 3 threads, 2 preemptions; a 100-branch per-execution limit fails rather than silently passing. | Covers try-acquire/release and leak/over-capacity assertions—not fairness, blocking waiters, async cancellation, or production networking. |
| Miri (`+nightly-2026-06-01`) | Safe moves and an isolated raw `Box` owner with documented dereference/reclaim invariants. | Runs no Loom, RNG, native FFI, or allocation counter. **UNVERIFIED** locally on Windows (no nightly/Miri installed). CI defines a pinned-nightly Ubuntu gate; configuring it is not a hosted result. The 2026-06-01 manifest was checked to contain Miri; no global toolchain was installed. |

## Allocation measurement

On local `x86_64` Windows/MSVC, `rustc 1.96.0`, release allocation output was:

```json
{"arc":{"alloc":0,"realloc":0},"vec":{"alloc":32,"realloc":0},"exactCollect":{"alloc":1,"realloc":0},"growingCollect":{"alloc":1,"realloc":6},"checksum":32640}
```

Setup and reporting allocations are excluded in this single-threaded process. The counter forwards `System`'s allocation contracts unchanged and measures event counts—not bytes, RSS, or speed. `Arc` still incurs atomic reference-count operations; sharing is appropriate only when ownership permits it. `Vec` growth and `collect` specialization are toolchain-sensitive: assertions intentionally detect changed implementations rather than establish a language guarantee.

## Failure sensitivity

Sensitivity was exercised by introducing deliberate faults (all restored and rerun successfully):

- Broken permit acquisition exceeded capacity in Loom.
- Dropping the byte value failed both ownership cases.
- A constant sum failed the wider-integer oracle.
- Copying payloads in the `Arc` path failed the zero-allocation assertion.

Primary API references: [Loom Builder](https://docs.rs/loom/0.7.2/loom/model/struct.Builder.html), [proptest 1.9.0](https://docs.rs/proptest/1.9.0/proptest/), [Miri](https://github.com/rust-lang/miri).

## Measuring a proposed crate boundary

The independent fixture boundary earns its cost by keeping specialized optional dependencies outside the dependency-free auditor core. It does not establish a universal crate count or claim that splitting crates speeds compilation. Before moving production modules, compare baseline and candidate checkouts with the same compiler, features, lockfile, target, and representative change; inspect cohesion, public API, and dependency DAG alongside timings.

`measure-build.ps1` accepts two manifests and produces raw clean/warm build times, metadata package counts, and Cargo HTML timings in separate output directories. A same-manifest run only verifies the measurement harness. Use actual baseline/candidate checkouts for an architectural comparison; repeat/interleave runs, then measure incremental rebuilds after an identical representative edit. Do not interpret one clean build as latency evidence for the application.

```powershell
./examples/verification-contracts/measure-build.ps1 -BaselineManifest C:/baseline/Cargo.toml -CandidateManifest C:/candidate/Cargo.toml -OutputDirectory C:/measurements/crate-boundary
```
