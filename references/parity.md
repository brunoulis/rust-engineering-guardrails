# Deterministic parity, migration and differential testing

**With rust-anything:** when the port runs through rust-anything, its `record` (`cases.jsonl`), `diff`, `known-diffs.jsonl` and `gate` replace steps 1–3 and 7 below. Do not hand-write a second golden corpus beside its recording, and never edit `cases.jsonl` or the generated bindings. The area checks below remain review input for `src/port.rs`.

## Tool-governed ports (rust-anything and fast-anything)

In a rust-anything port (a crate with `rust-anything.json`), rust-anything's steps and scope govern: one unit at a time, write only `src/port.rs`, port the behavior as it is, and keep its recording, `known-diffs.jsonl` and approvals. Use this skill for the Rust quality of `port.rs`. Done means both `rust-anything gate <crate>` and `rust-guardrails gate <crate>` pass; ours leaves the generated bindings to rust-anything's gate.

In a fast-anything port (a crate under `.fast/ports/<id>/`), its loop governs: read `TASK.md` and `rust/RULES.md`, write only `src/lib.rs` (Python, Node/TS) or `src/port.rs`, keep function and module names, never edit the recordings or the original function, and enable only after `fast-anything verify <id>` passes. Done means `fast-anything verify <id>` and `rust-guardrails gate .fast/ports/<id>` both pass. To choose: one hot pure function swapped in place, fast-anything; a unit, module, batch or whole app, or intended differences, rust-anything; never both for one function. With both tools in one repository, `rust-guardrails gate .` at its root must pass too: only there do `port-overlap` and `fast-anything-sync` run.

## Intended differences: `known-diffs.jsonl`

A difference from the original is either a bug in the new code or a decision the user made. Record only the second kind, and only after the user says yes, one line per case beside `Cargo.toml`:

```json
{"fn": "count_words", "args": ["a\u00a0b"], "actual": {"ok": 2}, "reason": "the user approved splitting on all Unicode whitespace"}
```

The differential test passes that case only with exactly `actual`. It fails once the case matches the original again, and it fails when no recorded case uses the line, so a forgotten exception cannot hide a regression. Remove the line then. `rust-guardrails gate` checks that every entry has `fn`, `args`, `actual` and a `reason`, rejects duplicates, and names the entries added since the last passing gate. Land those behavior changes apart from the port or refactor that preserves behavior. The format is rust-anything's, so the same file works under both tools. [examples/differential-parity](../examples/differential-parity/) is a runnable test to copy: change only its `call` function.

**Read failures by difference, not by case.** The example's `compare` groups mismatches by function and by where the outcome first differs (the JSON path and the kind: `text from char 0`, `number`, `missing in Rust`), largest group first, with the first case as an example. One cause usually breaks many cases. Fix the largest group, rerun, and expect new groups to appear: the first difference can hide the next, so a drop in matches after a fix is not necessarily a regression.

**Share failing diffs as fingerprints when the data is private.** With `PARITY_REDACT=1`, every value in a failure is replaced by a fingerprint: `len N hash H`, where N counts the characters of the value's compact JSON and H is its FNV-1a 64 hash. Only the function name, the path and the kind stay visible, so the groups read the same; arguments are fingerprinted too. Object keys inside a difference path (`$.email`) stay visible and may carry data, so check them before sharing. Only the value `1` turns redaction on. Equal values share a fingerprint, so compare runs by fingerprint and report only the groups whose kind is new.

**Report the match rate, not only pass/fail.** The example's `compare` returns `checked`, `matched` (equal to the original) and `known` (listed differences that gave exactly their `actual`), and the failure message opens with `7/11 cases match`. A green run says the recorded cases agree; the rate is the number to track while porting and to put beside a "done" claim, because a test can pass while real inputs still differ: the recording only covers what was recorded. State how many cases were checked and how many are known differences, and widen the recording when real traffic shows inputs it lacks.

**Add stage checkpoints for multi-step units.** When a function is a pipeline, record each stage's output next to the final one, in pipeline order (`{"ok": {"1-words": [...], "2-lower": [...], "3-slug": "..."}}`). Object keys compare in sorted order, so the first difference names the first divergent stage (`slugify at $.ok.2-lower`) instead of only a wrong final string. Prefix the keys with the stage number so sorted order is pipeline order. The Rust side exposes the stages as functions and `call` runs them one by one; the original's staged values are recorded, never invented.

**Decide the numeric tolerance before porting.** Integers and strings must match exactly. Floats may need a tolerance that the user sets before the port starts, and it is recorded with the comparison. Never widen a tolerance to make a mismatch go away; changing it needs the user's approval, like a known difference.

**Record the traps.** These inputs break ports of text and numeric code more than any other: Turkish `İ`/`ı`, the Kelvin sign (`K`, which lowercases to ASCII `k`), zero-width joiners and spaces, non-ASCII whitespace (no-break, ideographic) and digits (Arabic-Indic, full-width), `-0`, `NaN`, infinities, values just past an integer type's range, empty input, and lone surrogates where the source language has UTF-16 strings. Record what the original does with each before porting, add them to `cases.jsonl`, and pin the port's answer in a characterization test. [examples/differential-parity/tests/traps.rs](../examples/differential-parity/tests/traps.rs) shows the table and two proptest properties (no panic on any input, a structural law) to copy.

**Test at the public boundary.** Before a port or a large refactor, prefer tests that drive the system from outside (the CLI, the HTTP API, the crate's public functions) over tests coupled to internals. The same black-box suite then runs unchanged against the old and the new version, and does not have to be rewritten with the code.

**Compare without repeating effects.** A differential or shadow run must not write data, charge, send or call real services twice. Run the effect once in the reference path, and feed the new path recorded inputs and responses or fakes. A new path that performs effects is a second production system, not a comparison.

**Compare at equal configuration.** Record the feature and cfg set, target and profile beside each comparison, and compare the original and the port only under the same one. A difference seen under `--features x` says nothing about the default build. Each known difference may carry an optional `"cfg"` field (`"cfg": "default"`) naming the set it was observed under. For Cargo features, run `cargo hack --each-feature`, or `--feature-powerset --depth 2`, when installed; for one combination use `rust-guardrails gate --cargo-arg --features=x`. Never run every combination by default: the count grows exponentially.

## Moving a function from fast-anything to rust-anything

A fast-anything port that has outgrown one function (a module, a batch, intended differences) moves to rust-anything; the function is never enabled in both (`port-overlap` fails).

1. `fast-anything disable <id>` switches the original back on.
2. `rust-anything bridge <repo> <unit>` makes the crate. Start its `src/port.rs` from the verified `.fast/ports/<id>/src`, and keep the behavior as it is.
3. Turn the fast recordings into rust-anything inputs: one `{"fn": "<func>", "args": ...}` line per line of `.fast/ports/<id>/recordings.jsonl` (keep `args`, drop `result`: rust-anything records the original's output itself), then `rust-anything record <crate dir> --inputs <file>`.
4. `rust-anything diff <crate dir>` must pass before `rust-anything enable <crate dir>`. Intended differences go in `known-diffs.jsonl`, not in the code.

## Porting from TypeScript, Java, C++ or existing Rust

Do **not** translate the original inheritance/object graph literally into one mutable Rust God object. First extract behavioral contracts, state transitions, data dependencies, error behavior and observable ordering. Preserve behavior while designing Rust ownership intentionally.

1. Freeze a baseline fixture corpus: smallest case, edge cases, pathological sizes, realistic workloads, deterministic RNG seeds.
2. Produce versioned golden results and, for state machines, periodic snapshot hashes. Treat hashes as **regression detectors**, not cryptographic proofs of equality; diagnose mismatches by comparing structured state.
3. Run differential tests against the reference implementation on the same inputs. Compare full outputs and relevant internal state when possible. Include error paths and events, not just successful outputs.
4. For floating point, define target architecture, rounding, serialization, tolerance and whether *bitwise* equality is required. Floating-point reassociation or different libraries may alter results.
5. For hash tables, preserve iteration order where it is observable; `HashMap` traversal order is not a deterministic contract. Verify the chosen ordering instead of assuming it.
6. For ECS/arenas, define entity insertion/deletion and ID reuse semantics before replacing pointers. Use generational keys if stale IDs could be reused.
7. On optimized paths, rerun exact parity and performance checks. Never delete failing golden cases to make benchmarks green.

### Keep the original and the port in step

While the original is still maintained, a change to it that never reaches the port silently ends the parity. Declare both sides in `[gate]` (`original = ['py/**']`, `port = ['src/**']`, or `--original` and `--port`) and `rust-guardrails gate` fails `port-sync` when a file under `original` changed against `--base` without any change under `port`. A change that really needs no port change (a comment, a docstring) goes in its own commit whose message has a `Port-Sync-Exempt: <why>` line; run the gate with `--base` set to the commit before it, since the default `HEAD` has no commits in range and uncommitted changes are never exempt. For a rust-anything port, `rust-anything map` lists which original units are ported, so use it to decide which `port` globs and units a changed original file affects.

## Additional checks by area

- Rust/TS: `number` precision vs Rust integer widths, overflow/wrapping, sorted keys, JSON number/NaN behavior, timestamps, timezone, `null` vs absent.
- Rust/C++: integer conversions, object layouts, padding, alignment, ownership, allocation/deallocation pairs, destructor order, exceptions vs panics, ABI and threading contracts.
- Protocols/FFI: byte-for-byte wire fixtures, big/little endian, fuzz boundary inputs, error mapping.
- Rust game simulations: event order, RNG calls, scheduler phase ordering, replay hashes, and update-in-place semantics.

## When to stop

If parity fails, report the smallest divergent input and tick/event, then investigate the first divergent state field. No speed claim may supersede required correctness. Hash parity alone also cannot prove absence of latent bugs, memory leaks or performance debt.
