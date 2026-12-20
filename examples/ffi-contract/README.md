# Rust allocation contract consumed by real C

Independent dependency-free `cdylib` plus a C11 consumer. No native build is required to use the auditor.

## Build & test

From the skill root with Rust, CMake, and a C compiler:

```powershell
cmake -S examples/ffi-contract -B examples/ffi-contract/build
cmake --build examples/ffi-contract/build --config Release
ctest --test-dir examples/ffi-contract/build -C Release --output-on-failure --no-tests=error
```

## What is verified

`contract.h` defines opaque Rust ownership, exact integer types, status codes, valid-pointer preconditions, and null behavior. C exercises:

- 1,002 successful owners with one release each
- Null/error paths and output initialization
- A panic *after* allocation (an atomic live-owner count must return to zero)
- Re-allocation after the contained panic to prove continued process use

A deliberately incorrect panic status made CTest fail at the panic assertion; restoring the status returned CTest to green. These are contract tests, not sanitizer or arbitrary-invalid-pointer tests.

## Safety & unwind contract

- `panic = "unwind"` is required. `catch_unwind` contains Rust unwinding; it cannot contain process abort, allocation failure abort, foreign exceptions, or undefined behavior caused by invalid pointers.
- The default panic hook intentionally prints the contained panic to `stderr`.
- There is no callback/threading contract in this fixture.
- Never release the opaque pointer with C `free`, dereference stale pointers, or call free twice.

## Local verification & platform limits

Locally exercised on Windows `x86_64`, `rustc 1.96.0`, MSVC 19.50, Visual Studio 18 2026 (CMake/CTest came from Visual Studio's bundled CMake directory because they were absent from `PATH`). Linux/macOS commands are configured in CI, but local execution and hosted results on those platforms remain **UNVERIFIED**.

Primary reference: [Rustonomicon FFI](https://doc.rust-lang.org/nomicon/ffi.html).
