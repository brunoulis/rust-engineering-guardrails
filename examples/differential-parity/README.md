# Differential parity with known differences

A port, or a refactor that preserves behavior, checked against the original's recorded behavior.

## Files

| File | Role |
| --- | --- |
| `cases.jsonl` | One recorded call per line: `{"fn", "args", "ok"}` or `{"fn", "args", "error"}` (`rust-anything` records this format). |
| `known-diffs.jsonl` | Differences approved by the user: `{"fn", "args", "actual", "reason"}`, plus an optional `"cfg"` naming the feature/cfg set it was compared under (e.g. `"cfg": "default"`). |
| `tests/differential.rs` | The differential test harness. Copy it and change only `call`. |
| `tests/traps.rs` | Inputs that usually break ports (Turkish `İ`, Kelvin sign, joiners, non-ASCII spaces and digits, `-0`, `NaN`, values past an integer's range), pinned in a table, plus two `proptest` properties. |

## Run

```sh
cargo test --manifest-path examples/differential-parity/Cargo.toml --locked
```

Set `PARITY_REDACT=1` to replace every value in a failure with its fingerprint (`len N hash H`: `N` characters of the value's compact JSON, `H` its FNV-1a 64 hash), so a failing diff can be shared without its data. Function names, paths, and kinds stay visible; object keys inside a path stay visible too and may carry data.

## Parity rules & diagnostics

- **Exactness and stale exceptions:** Every case must match exactly, except the listed ones, which must give exactly `actual`. A listed case that matches the original again fails (`"remove the line"`), and so does a line no recorded case uses—a forgotten exception cannot hide a regression.
- **Grouped mismatches:** Unlisted mismatches are grouped by where they first differ, largest group first, so one cause shows up as one line. The `compare` tests exercise each of those failures. `rust-guardrails gate` additionally checks each entry's fields and reason, and names entries added since the last passing gate.
- **Stage checkpoints:** `compare` returns a `Comparison` (`checked`, `matched`, `known`, `problems`), and a failure opens with the match rate (`7/11 cases match`), so the report states how much agrees and not only that something fails. The `slugify` cases store each stage (`1-words`, `2-lower`, `3-slug`) sorted in pipeline order, so the first difference names the first diverging stage (`slugify at $.ok.2-lower`). Arrays omit the index so a stage wrong for many words forms one group.
- **Example difference:** The example's one difference is real—the original split words on ASCII whitespace only, and the port splits on all Unicode whitespace (`"a\u{a0}b"` is two words). Comparison is exact. Agree on any float tolerance with the user before porting, and never widen it to hide a mismatch.
