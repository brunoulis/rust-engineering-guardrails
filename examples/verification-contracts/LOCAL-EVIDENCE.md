# Local evidence, 2026-11-17

Host: x86_64 Windows/MSVC; rustc 1.96.0 (ac68faa20, LLVM 22.1.2), MSVC 19.50.35730.0. Commands run from the skill root. These results describe the working candidate, not hosted CI.

| Command | Actual result |
| --- | --- |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked` | 152 passed, 0 failed, 4 intentionally ignored |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --no-default-features` | 103 passed, 0 failed, 5 intentionally ignored (3 AST-only, 2 opt-in compiler integrations) |
| `cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked -- --ignored` | all 4 opt-in compiler integrations passed |
| `cargo clippy --manifest-path tools/rust-guardrails/Cargo.toml --locked --all-targets -- -D warnings` | passed |
| same Clippy command with `--no-default-features` | passed |
| `cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked` | 4 passed, 0 failed, 0 ignored |
| `cargo test --manifest-path examples/verification-contracts/Cargo.toml --locked --no-default-features --features loom --test loom` | 1 bounded model passed |
| fixture Clippy with `--all-features --all-targets -- -D warnings` | passed |
| FFI fixture Clippy with `--all-targets -- -D warnings` | passed |
| `cargo fmt --manifest-path <manifest> --all -- --check` for auditor and both fixtures | passed |
| release allocations executable | Arc 0/0, Vec 32/0, exact collect 1/0, growing collect 1/6 allocation/reallocation events; checksum 32640 |
| CMake Release build + CTest `--no-tests=error` for ffi-contract | real C consumer 1/1 passed; 1002 owners balanced; error and panic containment checked |
| `cargo miri --version` | unavailable on installed stable toolchain; no nightly installed, Miri UNVERIFIED locally |
| build measurement script, same manifest as both inputs | completed two clean/warm runs and retained separate metadata/HTML timings; harness smoke test only, no architecture comparison |

Auditor counts include existing embedded JSON parser unit tests in integration targets. No ignored default compiler integration was left unexecuted. Core AST-only cases are unavailable by design. No auditor dependency or lockfile changed.

Failure evidence before completion:

- All three original export cases failed because `--format guardrails` was rejected; the implemented exporter passed them. These exercise incomplete LLVM input, missing metadata/source fallback, original confidence, severity scale translation, and nullable benchmark blocker severity.
- The later workspace-only metadata regression initially exported COMPLETE and wrote a baseline. The corrected exporter reports INCOMPLETE/UNVERIFIED and refuses baseline creation.
- The intentionally broken permit pool failed Loom's capacity assertion; the restored atomics implementation passed.
- The intentionally lost owner value failed both ownership cases; the restored raw Box owner passed.
- A constant sum failed both explicit boundary vectors and the independent u64 oracle, shrinking to `[1]`; the retained seed passes with checked accumulation.
- Copying a Vec in the Arc path failed with 32 allocation events versus the required zero; Arc sharing passed.
- Mutating the native panic status to the wrong error code failed the real C test at its panic assertion; restoring the code passed CTest and a direct C executable run.

Linux/macOS native execution, hosted CI, Miri, sanitizers, arbitrary invalid-pointer behavior, unbounded concurrency and representative application latency remain UNVERIFIED. The 2026-06-01 official Rust distribution manifest advertises the pinned Linux Miri component; availability is not an execution result. The fixture READMEs describe bounds and prerequisites.
