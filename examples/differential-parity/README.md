# Differential parity with known differences

A port, or a refactor that preserves behavior, checked against the original's recorded behavior:

- `cases.jsonl`: one recorded call per line, `{"fn", "args", "ok"}` or `{"fn", "args", "error"}` (rust-anything records this format).
- `known-diffs.jsonl`: the differences the user approved, `{"fn", "args", "actual", "reason"}`, plus an optional `"cfg"` naming the feature/cfg set it was compared under (`"cfg": "default"`).
- `tests/differential.rs`: the test. Copy it and change only `call`.
- `tests/traps.rs`: the inputs that usually break ports (Turkish `İ`, the Kelvin sign, joiners, non-ASCII spaces and digits, `-0`, `NaN`, values past an integer's range), pinned in a table, plus two proptest properties.

```sh
cargo test --manifest-path examples/differential-parity/Cargo.toml --locked
```

Set `PARITY_REDACT=1` to replace every value in a failure with its fingerprint (`len N hash H`: N characters of the value's compact JSON, H its FNV-1a 64 hash), so a failing diff can be shared without its data. Function names, paths and kinds stay visible; object keys inside a path stay visible too and may carry data.

Every case must match exactly, except the listed ones, which must give exactly `actual`. A listed case that matches the original again fails ("remove the line"), and so does a line no recorded case uses. A forgotten exception therefore cannot hide a regression. Unlisted mismatches are grouped by where they first differ, largest group first, so one cause shows up as one line. The `compare` tests run each of those failures. `rust-guardrails gate` additionally checks each entry's fields and reason, and names the entries added since the last passing gate.

`compare` returns a `Comparison` (`checked`, `matched`, `known`, `problems`), and a failure opens with the match rate (`7/11 cases match`), so the report says how much agrees and not only that something does not. The `slugify` cases show stage checkpoints: the recorded outcome holds each stage (`1-words`, `2-lower`, `3-slug`), keys sort in pipeline order, and the first difference names the first stage that diverges (`slugify at $.ok.2-lower`). Arrays report the path without an index, so a stage wrong for many words is one group.

The example's one difference is real: the original split words on ASCII whitespace only, and the port splits on all Unicode whitespace (`"a\u{a0}b"` is two words). Comparison is exact. Agree a float tolerance with the user before porting, and never widen it to hide a mismatch.
