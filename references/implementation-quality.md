# Rust implementation quality

Use for features, bug fixes and additions during authorized refactoring. Choose simple ownership and the smallest complete behavior, preserving errors, safety and maintainability before brevity.

## Inspect and reuse

Read callers, data ownership, existing helpers, tests, features and the selected toolchain. Reuse project modules and error types first, then supported standard-library facilities and existing crates. Add a small function before speculative generic machinery. A new crate/trait/dependency needs a present cohesion, substitution, isolation or safety reason; a mature security/serialization dependency should not become homemade code simply to reduce dependencies.

Specify valid/invalid states, ownership/borrows, error propagation, arithmetic behavior and resource/concurrency limits. A clone is legitimate when the contract needs independent data or shared ownership; removing its token is not proof of a benefit. Keep safe wrappers/newtypes when they enforce invariants even with a single caller.

| Decision | Priority and evidence |
| --- | --- |
| Ownership and failure behavior | Correctness gate: borrowing, cleanup, cancellation and overflow |
| Trait, generics, extra crate or shared state | Explain concrete use and compatibility cost |
| Keep a clone/Arc/newtype/wrapper | Retain when its actual purpose earns the cost |
| Allocation or lock optimization | Measure the real workload rather than infer from syntax |

## Abstraction Budget Gate

Before creating a new file, module, `trait`, generic parameter, wrapper struct, factory, helper function, or workspace crate, answer:
1. Is there a **second real caller or runtime implementation** right now?
2. Does it enforce a real invariant or isolate a genuine boundary (Sans-IO, `unsafe`/FFI, public API stability, distinct ownership lifecycle)?
3. Could direct concrete code in the same module read cleanly top-to-bottom in under 30 seconds?
4. How many extra file jumps or trait-dispatch hops does a reader now have to trace?

If the answers favor keeping it concrete and local, **do not extract**. Re-evaluate only when real pain appears.

**What never counts as over-abstraction in Rust:** zero-cost newtypes that prevent ID/unit mixups (`struct UserId(u64)`), explicit `Result<T, E>` error propagation, RAII drop guards, and thin safe wrappers that encapsulate `unsafe`/FFI invariants. Never remove safety or type invariants in the name of brevity.

## Example: preserve checked totals

With an existing tested `line_total(&Line) -> Result<u64, PriceError>` and `PriceError::Overflow`, use borrowed lines and explicit error propagation:

```rust
pub fn invoice_total(lines: &[Line]) -> Result<u64, PriceError> {
    let mut total = 0_u64;
    for line in lines {
        total = total
            .checked_add(line_total(line)?)
            .ok_or(PriceError::Overflow)?;
    }
    Ok(total)
}
```

This needs neither a Pricing trait nor cloned input nor wrapping arithmetic. A trait becomes useful when the project actually requires multiple implementations or an isolation boundary; keep that evidence-based abstraction.

Verify empty input, normal sum, per-line multiplication overflow, aggregate overflow and continued input availability. Run actual selected features/targets, tests and applicable Clippy checks; add property/Miri/Loom/FFI checks according to the changed risks and available environment. Recommended commands are not executed evidence.

Review the resulting diff for redundant clones/conversions, repeated validation and unneeded public/generic APIs, without weakening safe ownership or replacing clear control flow with dense combinators.

## Planning mocks and temporary prototypes

- **Real Rust, rendered or open and ready:** when the user or plan asks for a mock/preview of a Rust-owned target (native window/HUD/overlay, GUI/TUI, CLI, or crate API prototype), build it as runnable Rust code using the project's real Rust stack and synthetic/stubbed inputs. Present the real result yourself without asking the user to run `cargo run`: by default, render and capture real screenshots (or real CLI/TUI output) from that Rust mock and share them in chat or embed them in the plan Markdown; launch/open a live interactive/clickable preview only when the user or a project rule explicitly requests an interactive mock to validate live behavior. Never substitute HTML/CSS/web or external mockups, and never dump snippets or `cargo run` commands for the user to execute manually.
- **Respect language boundaries:** if the mocked target is not Rust—a non-Rust program or a part of a polyglot repository owned by another language/stack (such as a Flutter screen/widget in a Flutter+Rust app)—do not mock it in Rust; build the mock in the language and renderer that owns that surface (or what the user explicitly requested). For a hybrid feature spanning multiple stacks (e.g., Rust + Flutter), mock each surface in its owning stack (Rust parts in Rust, Flutter parts in Flutter) and remove temporary mock scaffolding from every touched side.
- **Isolate, stop, and delete throwaway code yourself:** keep temporary mock files, preview `examples/`/binaries, stub flags, fake fixtures, and temporary capture artifacts in the repo isolated so they unwind cleanly; avoid unapproved `Cargo.toml`/`Cargo.lock` dependency additions and never update `.rust-guardrails/gate-baseline.json` from temporary mock code (`--no-update-baseline`). Once approved and replaced by the real implementation (or rejected), stop any running preview process and delete all temporary mock scaffolding and capture files yourself (do not hand manual cleanup commands to the user) unless the user explicitly asks to keep them (e.g. as a permanent example or fixture), and verify via `git status`/`git diff` and `gate` that none remains before handoff.

## Optional cooperation

If an installed Ponytail skill is available and relevant, use it to challenge unnecessary work; otherwise the local decisions above are sufficient. An available Ponytail Review can supply a second pass on the actual change and connected code. Neither integration installs packages/frameworks, changes the user's scope, replaces language contracts or weakens validation, security, accessibility or tests. Keep legitimate abstractions and readable control flow when they earn their cost.

Superpowers can supply implementation/verification discipline and EGM can challenge complex designs; neither is required. Keep the process proportional: an obvious correction needs no new design document or ceremonial checklist. Record substantive reuse/retention decisions and actual checks in the existing handoff.

Upstream context checked 2026-11-17: [Ponytail generation](https://github.com/DietrichGebert/ponytail/blob/96608e078b2d5ea607c5c3b8b5a54d1c1fba6846/skills/ponytail/SKILL.md), [Ponytail Review](https://github.com/DietrichGebert/ponytail/blob/96608e078b2d5ea607c5c3b8b5a54d1c1fba6846/skills/ponytail-review/SKILL.md). The local guidance is an independent adaptation, not a bundled copy or performance claim. [Vercel's rule template](https://github.com/vercel-labs/agent-skills/blob/main/skills/react-best-practices/rules/_template.md) informs the conditional/example format, not language rules. [Anthropic's skill evaluation guidance](https://github.com/anthropics/skills/blob/main/skills/skill-creator/SKILL.md) informs controlled comparison, not proof of an improvement here.


## When removing behavior or changing generated contracts

Use [removal/consumer evidence](refactoring.md) when replacing or deleting behavior, [generation authority/freshness](verification.md) for affected generated data, and [contract-focused verification](verification-intelligence.md) for independent expected results. Reuse existing handoff slots; unaffected small changes need no extra process.
