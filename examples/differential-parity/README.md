# Differential parity with known differences

A port, or a refactor that preserves behavior, checked against the original's recorded behavior:

- `cases.jsonl`: one recorded call per line, `{"fn", "args", "ok"}` or `{"fn", "args", "error"}` (rust-anything records this format).
- `known-diffs.jsonl`: the differences the user approved, `{"fn", "args", "actual", "reason"}`.
- `tests/differential.rs`: the test. Copy it and change only `call`.

```sh
cargo test --manifest-path examples/differential-parity/Cargo.toml --locked
```

Every case must match exactly, except the listed ones, which must give exactly `actual`. A listed case that matches the original again fails ("remove the line"), and so does a line no recorded case uses. A forgotten exception therefore cannot hide a regression. The three `compare` tests run each of those failures. `rust-guardrails gate` additionally checks each entry's fields and reason, and names the entries added since the last passing gate.

The example's one difference is real: the original split words on ASCII whitespace only, and the port splits on all Unicode whitespace (`a b` is two words). Comparison is exact. Agree a float tolerance with the user before porting, and never widen it to hide a mismatch.
