# Architecture, ownership and data structures

## Resolve borrow conflicts without local appeasement debt

1. Identify the exact mutable and immutable borrows, their lifetimes, and whether the data is logically disjoint. Don't fix borrow errors by blindly copying data.
2. Shrink borrow scope; split fields where legal: `let (map, units) = (&self.map, &mut self.units);`.
3. Move computation into a function taking `&Map, &mut Units, &mut Scratch` instead of accepting `&mut Game`.
4. If objects must refer to each other dynamically, compare: stable/generational IDs, owned command queues, ECS, arena/slotmap, actor/message passing, or interior mutability. Benchmark important access patterns.
5. Use `clone` when actually expressing required value semantics/snapshot isolation, when cheap enough, or to reduce complexity where measured impact is negligible. Record why.

`#[derive(Clone)]` does not require cloning. `Arc::clone` increments a refcount; `Arc::new(frame.clone())` copies the frame before wrapping. `Vec::clone` generally duplicates elements/allocation; `Vec::clear` retains capacity. `collect` *may* allocate, but not every `collect` necessarily incurs heap allocation. Examine the destination.

## Progressive Structure Ladder

Start at the **lowest level** that keeps ownership clear, testable, and safe. A reader should understand an endpoint, command, or operation **top-to-bottom in under 30 seconds** without bouncing across 5 forwarding files. Move up a level only when concrete reuse, Sans-IO isolation, multiple real implementations, or measured build/coupling pressure require it — never by habit or LOC count.

### Level 0 (Default) — Small feature or module (1 flat file)
```text
src/
  lib.rs          # or main.rs
  tasks.rs        # structs, free functions, direct queries/handlers, and unit tests together
```
Keep types, validation, direct DB queries (`sqlx`/concrete store is already the repository), and behavior colocated in one flat module. Plain structs and free functions beat single-implementation traits, forwarding `Service`/`Repository` structs, and empty `types/`/`traits/`/`mappers/` folder trees.

### Level 1 — Medium feature with real reuse or Sans-IO boundary (2–3 flat files)
```text
src/
  orders/
    mod.rs        # thin entry points / handler or CLI dispatch
    store.rs      # shared queries or multi-statement transactions (2+ callers)
    rules.rs      # pure Sans-IO state transitions / validation tested without I/O
```
Split into 2–3 flat modules **only** when logic has **2+ real callers** (e.g., HTTP handler + background worker/CLI) or benefits from separating pure Sans-IO business rules from sockets, filesystem, clocks, or platform APIs.

### Level 2 — Polymorphic boundary, `unsafe`/FFI isolation, or earned workspace crate
Introduce a `trait` port or split a new workspace crate **only** when at least one of these holds:
- There are **2+ real runtime implementations** (e.g., real external client + deterministic fake at a network edge, or multiple concrete backends).
- There is a **distinct trust, `unsafe`/FFI, or compilation boundary** (`#![forbid(unsafe_code)]` split, isolated FFI crate, or measured build/feature separation justified via `references/crate-boundaries.md` and `templates/crate-decision.md`).
- Generic algorithms genuinely require trait polymorphism over multiple concrete types.

**Existing layered repositories:** preserve local conventions during scoped edits — do not reorganize working code just to match a ladder. Copy the **simplest sibling** module as your model, not the most elaborate one. For HTTP/CLI handlers, keep one consistent shape (parse/validate → authorize → call logic/query → respond) with **one error mapping path** (e.g., `IntoResponse` or a single domain error conversion) rather than repeating `match err` ladders across handlers. The bundled auditor surfaces over-abstraction and error-ladder leads (`single_impl_trait`, `passthrough_function`, `delegating_wrapper`, `repeated_error_match`) as `Info` signals in `report` and checks handler hop depth via `rust-guardrails trace . --format agent` (`PINBALL_INDIRECTION`).

## Structure by responsibility, not arbitrary crate count

Prefer narrow types: `WorldState`, `Map`, `EntityStorage`, `TraversalScratch`, `Renderer`, `IOAdapter`, `Simulation`. Split modules for comprehensibility; split crates only when an evidence-backed comparison shows meaningful benefits over modules or a single `lib.rs`/`main.rs` package. A 3-crate workspace is an example, **not** a mandatory target. Splitting blindly can increase build graph complexity, public API surface, and feature-resolution interactions. **Required for crate changes:** `references/crate-boundaries.md` and `templates/crate-decision.md`.

Keep business rules separate from sockets, filesystem, graphics, clocks or platform APIs when that enables reproducible tests (Sans-IO). Prefer `&[T]`, `&str`, `&mut [T]` and purposeful custom views over passing a giant `&mut Self` through every helper. Avoid gratuitous abstraction: `trait` only when real substitutability, multiple implementations, testing seams or generic algorithms benefit.

## Newtypes and states

Newtypes prevent mixing semantically different scalar identifiers:

```rust
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
struct PlayerId(u32);
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
struct SessionId(u32);
```

Use enums for explicit transitions and state; typestate is useful for critical compile-time invariants but not obligatory for every workflow. Consider exhaustive matching, invalid-state prevention, API visibility, and error semantics.

## Storage choices

- `Vec`: locality, contiguous traversal, stable *indices only if deletion/reordering policy allows*.
- Slotmap/generational arena: identity survives reallocation and deletion does not silently redirect old IDs to a new entity; versioned-key overhead, holes, cache locality, and different iteration costs still matter. Prefer typed keys per entity kind.
- `HashMap`/`HashSet`: flexible lookup, but compare memory/cache costs with dense slots only if IDs are bounded/dense.
- ECS: useful for many entities with heterogeneous components/queries, not a free speed win or universal requirement. Porting OOP engines to Bevy requires semantic redesign, not transliteration.
- SoA vs AoS: choose based on dominant operations and measured cache behavior; avoid switching only for fashion.

## `std::mem::take` and temporary invalid states

`mem::take(&mut self.field)` swaps the value for `Default` and returns the original. Before using it, answer:
- Can any nested call observe `self.field` while empty?
- Can control flow return early? Can code panic before restoration? What invariant exists under unwind?
- Does the temporary state violate externally observable behavior?
- Is `std::mem::replace`, field splitting, `Option::take`, extracting a transaction struct, or owned commands clearer?

If an operation relies on restoring borrowed state, structure the API so restoration is enforced and tested, or avoid checkout. RAII may help, but borrowing `&mut self` while guard owns a field can still block helper calls.

## Unsafe/FFI decision

Use `#![forbid(unsafe_code)]` for pure safe-Rust crates when feasible. For unavoidable unsafe/FFI, contain code in a dedicated module/crate and document `// SAFETY:` invariants, aliasing, lifetime, allocation/deallocation ownership, thread-safety, panic across boundaries, alignment, endian, layout and ABI. The skill never asks the agent to bypass the borrow checker with `unsafe`.
