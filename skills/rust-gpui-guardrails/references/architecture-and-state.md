# Architecture, Dependencies, and State Model

Use this reference when inspecting a GPUI project's dependency graph, choosing UI primitives, structuring crates/modules, mounting `Root`, or designing reusable component APIs. Cite `GPUI-API-01` and verify exact method signatures against the resolved source in `Cargo.lock` or fork checkout whenever upstream `0.3.x` and `main` diverge.

## Stack and Fork Detection Matrix

Inspect `Cargo.toml`, `Cargo.lock`, and workspace `[patch]` tables before writing code. Never force migration between supported stacks:

| Stack | Manifest Signal | Key Characteristics & Adaptation Notes |
| --- | --- | --- |
| Pure `gpui` + `gpui_platform` | `gpui`, `gpui_platform` | Direct GPUI windows, entities, and elements. No component `Root` required unless you add a component layer. |
| `gpui-kit` umbrella | `gpui-kit` | Single-crate re-exports (`gpui`, `base`, `component`, `assets`, `platform`). Upstream `gpui-kit` may track GPUI `main` APIs (e.g., `ScrollDelta::Pages`, `BgraImage`) that differ from crates.io `0.3.0`; check resolved source (`GPUI-API-01`). |
| Standalone component crates | `gpui` + `gpui-component` / `gpui-base` | Pin compatible versions across `gpui` and component crates. Keep `gpui-base` headless/theme-agnostic. |
| `gpui-fast` backend | `default-features = false` + explicit feature layers | Guard against any transitive dependency unifying `gpui-pre` back in. Untracked external state needs explicit `cx.notify()` / `cx.refresh_windows()` (see `async-and-performance.md`). |
| Git/path/`[patch]` fork | `git =`, `path =`, or `[patch.*]` (e.g., `brunoulis/gpui_overlays`, `paceforge/main`) | First-class supported configuration. Require a brief comment next to the manifest/patch entry stating **rationale** and **upstream tracking/commit**. |

## Dependency and License Hygiene (`GPUI-DEP-01` — P0 · `Enforced` (`cargo deny` when configured) + `Review`)

- **Never allow accidental duplicate `gpui` versions** in `Cargo.lock`. Run `cargo tree -d` after adding or updating any UI crate; resolve mismatches via aligned versions or explicit `[patch]`.
- **Never unintentionally unify `gpui-pre` over `gpui-fast`** when the project selects `gpui-fast` with `default-features = false`. Inspect `cargo tree -e features` if feature drift is suspected.
- **Never copy GPL-3.0 `zed/ui` or `zed/theme` source** into permissive (MIT/Apache-2.0) or proprietary crates without explicit legal/user approval. Re-implement patterns cleanly against public APIs.
- **Never carry undocumented forks** or local `[patch]` overrides without a rationale comment and upstream sync reference.

## Layering, Init Order, and `Root` (`GPUI-ARCH-01` — P1 · `Review`)

### Downward Layer Dependencies
- **Never import `gpui-component` theme, colors, or styled widgets inside `gpui-base`** (or any headless primitive layer). Dependencies flow strictly downward: app/features → component chrome → headless base → `gpui` core.
- Keep domain models, formatters, and pure geometry independent of `Window` and `App` so unit tests stay fast and decoupled.

### Deterministic Initialization Order
When using `rust-i18n` together with `gpui-kit` / `gpui-component`, initialize in one fixed sequence before opening windows:

1. Register locale extensions (`rust_i18n::extend!`) **before** `gpui_kit::init(cx)` (exact macro/helper name per `GPUI-API-01`).
2. Call `gpui_kit::init(cx)` (or the component crate's equivalent init hook).
3. Register bundled/custom fonts (`cx.text_system().add_fonts(...)`) **before** opening the first window so initial shaping uses the right fallbacks.
4. Configure or load the active theme tokens.
5. Open windows and wrap each component-hosted window content tree in `Root`.

### One `Root` per GPUI Window or Surface
- **Never mount multiple `Root` wrappers inside the same GPUI window** (e.g., per page, tab, or panel). Mount exactly **one `Root` per GPUI window or GPUI-hosted surface** that hosts component overlays (dialogs, sheets, popovers, notifications).
- **Never assume GPUI owns the sole OS window** inside an embedded host such as Flutter; each GPUI window/surface owns its own `Root` when it uses component overlays.
- **Never force `Root` onto bare `WindowKind::Overlay` HUDs** that render deliberate transparent canvases without component overlays.

### Entity Ownership Boundaries
- **Never create child `Entity<T>` values inside `render()`.** Allocate persistent child entities in constructors, setup methods, or explicit event handlers so state, subscriptions, and focus handles survive redraws.
- **Never store data catalogs as `Vec<Entity<Row>>`.** Keep list/table datasets as plain Rust structs (with `SharedString` for retained text). Wrap only interactive stateful sub-views, editors, or asynchronously managed units in `Entity<T>`.

## Primitive Selection

Choose the lightest primitive that owns the needed lifetime:

| Need | Preferred Primitive | Avoid |
| --- | --- | --- |
| Stateless layout, buttons, badges, cards, cells derived from props | `RenderOnce` (with `#[derive(IntoElement)]`) | Wrapping every row or badge in `Entity<T>` |
| Retained mutable state, subscriptions, async tasks, `FocusHandle`, event emitter | `Entity<T>` implementing `Render` | Rebuilding state in `render()` or stuffing domain state into globals |
| Direct procedural 2D drawing (charts, gauges, telemetry traces, custom borders) | `canvas()` (with shared geometry across measure/hit-test/paint) | Hundreds of nested `div()` nodes for continuous curves or dense grids |
| Custom Taffy layout node, low-level prepaint/paint control, custom hitboxes | Manual `Element` (`request_layout` / `prepaint` / `paint`) | Abusing `canvas()` for flow layout or mutating unrelated entities in `prepaint()` |

## Element Identity and Keyed State (`GPUI-ID-01` — P1 · `Test` + `Review`)

- **Never derive `ElementId` from mutable list indices, translated labels, or UUIDs generated inside `render()`.** Use stable domain IDs (or composite `(stable_owner_id, item_id)` tuples) so scroll positions, hover/click state, and animations stay attached to the right item across reorders, filtering, and locale changes.
- **Never store domain data in `window.use_keyed_state` inside virtualized lists.** `use_keyed_state` is strictly for ephemeral viewport/UI state (e.g., transient hover/expansion state tied to a stable element ID). Domain records live in the owning model/`Entity` so scrolled-out rows do not lose or leak state.

## Text, Component APIs, Exhaustiveness, and Reuse Keys

- **`SharedString` vs `String` vs `&str`:** use `SharedString` for retained UI strings cloned on every render (zero-copy `Arc`/`&'static str` sharing); use `&str` for short-lived borrowed inputs; keep `String` for mutable builders or scratch formatting inside event/compute paths.
- **Constructor + builder API:** **never expose `pub` struct fields** on reusable UI components. Provide a focused constructor taking required inputs plus chainable builder methods for optional configuration, keeping invariants enforceable across versions.
- **Exhaustive enum matching:** match domain and variant enums exhaustively instead of catch-all `_ =>` arms when new variants need distinct rendering, layout, or input semantics.
- **Reuse-key completeness:** whenever caching measured text, shaped lines, layout metrics, rendered bitmaps, or `PartialEq` display snapshots, include **every** input that changes the output (options, font/theme metrics, scale factor/DPI, locale/RTL, and ownership epoch). Missing one dimension serves stale UI across theme, zoom, or settings switches.
