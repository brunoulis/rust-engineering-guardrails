# Rust Engineering Guardrails — GPUI, GPUI Kit & Embedded Overlays Multi-Skill Suite Design

**Date:** 2026-12-27
**Target version:** Skill `1.7.0` (auditor `rust-guardrails` stays `1.5.0`, MSRV stays `1.96`; `contracts/guardrails-report.schema.json` unchanged)

## Intent and Why

`rust-engineering-guardrails` already governs general Rust architecture, ownership, concurrency, FFI, verification, and generic native window layout (`references/native-layout.md`), but native desktop UIs built with **GPUI**, **GPUI Kit**, standalone **`gpui-component` / `gpui-base`**, or **custom embedded forks such as `brunoulis/gpui_overlays` (`paceforge/main`) running inside a Flutter host** expose runtime and platform failure modes that generic Rust rules do not prevent: `Entity::update` double-lease panics, dropped `Task` / `Subscription` silent cancellations, impure `render()` redraw loops, main-thread stalls from confusing `cx.spawn` with `cx.background_spawn`, panics aborting a Flutter host across `extern "C"` trampolines, `"Task polled after completion"` panics after dropping an embedded `ApplicationHandle`, broken modal focus restoration, Taffy flex clipping, literal colors/pixels breaking theme/zoom, and API hallucinations imported by analogy with React, CSS, or Flutter.

Following the proven multi-skill suite architecture established in `brunoulis/flutter-engineering-guardrails`, this design evolves `rust-engineering-guardrails` from a single root skill into a curated **3-skill suite** (1 core + 2 self-contained GPUI companion skills under `skills/`). Rules are written in **verifiable negative polarity** ("Never…") with **1-level progressive disclosure** inside self-contained skill folders, honest verification tiers (`Enforced` / `Test` / `Review`), and **manifest-driven stack flexibility** so pure `gpui`, `gpui-kit`, `gpui` + `gpui-component`, `gpui-fast`, and `brunoulis/gpui_overlays` (`paceforge/main`) embedded inside a Flutter host all work cleanly without blocking user choices.

## Goals, Non-Goals, and Anti-Goals

### Goals
- Evolve `rust-engineering-guardrails` into a **3-skill suite** (`rust-engineering-guardrails` at root + `skills/rust-gpui-guardrails/` + `skills/rust-gpui-design-system/`).
- Keep every companion skill under `skills/<name>/` **strictly self-contained** (zero relative Markdown links escaping `skills/<name>/`) so symlinks, Windows NTFS directory junctions, and `--copy` installs work identically across all 10 supported harnesses.
- Apply **1-level progressive disclosure** inside `skills/rust-gpui-guardrails/`: a compact `SKILL.md` entry point (~90–115 lines, P0 prohibitions + 1-level routing table) linking directly to 5 focused internal reference files (`references/*.md`, each <= ~2.6k tokens). Keep `skills/rust-gpui-design-system/SKILL.md` compact and self-contained.
- Keep all GPUI rules **non-blocking and manifest-driven**: inspect `Cargo.toml`, `Cargo.lock`, and `[patch]` first; support pure `gpui`, `gpui-kit`, standalone `gpui-component`/`gpui-base`, `gpui-fast`, and custom forks without forcing stack migrations.
- Include **first-class, source-verified guardrails for `brunoulis/gpui_overlays` (`paceforge/main`) embedded in a Flutter host** inside `skills/rust-gpui-guardrails/references/embedded-flutter-and-overlays.md` (covering `ApplicationHandle` teardown, `platform_panic_boundary` / `platform_poisoned` / `set_platform_panic_hook`, `.fallible()` for tasks outliving `App`, `WindowKind::Overlay` + `OverlayOptions` + `OverlayPresentation::Immediate` + `window.request_early_frame()`, `window.set_input_region()`, `paint_antialiased_rect` / `paint_antialiased_outline`, `PartialEq` diffing before `cx.notify()`, host process rules like no `set_app_identity` and `PerMonitorV2`, and manual frame delivery in tests).
- Port the multi-skill installer and validator architecture from `flutter-engineering-guardrails` to `install.sh`, `install.ps1` (Windows PowerShell 5.1 compatible), `.github/scripts/verify-repo.py`, and `.github/workflows/skill-ci.yml`.
- Preserve full backwards compatibility for existing `rust-engineering-guardrails` installations, auditor CLI/report schemas, `scripts/run-guardrails.*`, `scripts/clean-cache.*`, and Stop hook.

### Non-Goals
- Adding new GPUI-specific AST detectors, CLI subcommands, or report schema changes to `tools/rust-guardrails` (only bump the reported `"skillVersion"` literal in `tools/rust-guardrails/src/report.rs` from `"1.6.0"` to `"1.7.0"` to keep version parity).
- Modifying `contracts/guardrails-report.schema.json`, `examples/`, or `tools/rust-guardrails/Cargo.lock`.
- Hardcoding project-specific domain widgets (e.g., individual sim-racing telemetry panels) into the reusable skill; keep guardrails focused on reusable GPUI / GPUI Kit / `gpui_overlays` embedded-overlay contracts.

### Anti-Goals
- Blocking valid user dependency setups (such as pure `gpui`, `gpui` + `gpui-component`, `gpui_overlays` git/path/`[patch]` forks, or `gpui-kit` on GPUI `main`) with rigid upstream-only bans.
- Assuming GPUI always owns the sole OS window or `Root` when running embedded inside a Flutter host or rendering transparent click-through HUD overlays.
- Forcing `gpui-kit` chrome (`Root`, dialogs, `cx.theme()`) onto bare `WindowKind::Overlay` telemetry/HUD surfaces that deliberately render transparent custom canvases.
- Copying GPL-3.0 source code from Zed (`zed/ui`, `zed/theme`) or verbatim copyrighted prose from external repositories.
- Adding multi-level routing (`SKILL.md` → sub-router → reference) or relative links that escape a companion skill directory.
- Presenting informal blog numbers or host-specific measurements as universal benchmarks (preserve `rust-engineering-guardrails`'s evidence-before-claims policy).

## Approaches Considered

| Approach | Summary | Trade-off | Decision |
| --- | --- | --- | --- |
| **Option A: Core + 2 GPUI Companion Skills** | Keep `rust-engineering-guardrails` at root; add `skills/rust-gpui-guardrails/` (5 internal 1-level refs including `embedded-flutter-and-overlays.md` grounded in `brunoulis/gpui_overlays` `paceforge/main`) and `skills/rust-gpui-design-system/` (desktop design tokens, `rem` scale, control semantics, spatial rhythm, copy). | Mirrors `gpui-kit` vs `gpui-kit-design-guides` and Flutter's specialist split: design guidance never bloats runtime/embedded debugging, embedded/fork rules load strictly on demand via 1-level routing, and catalog footprint stays tiny (only 2 new skills). | **Selected** |
| Option B: Core + 1 Unified GPUI Skill | Bundle all runtime, embedded/overlay fork rules, testing, and desktop design rules inside `skills/rust-gpui-guardrails/`. | Minimal skill-list footprint (1 new skill), but visual design guidance shares the same trigger as runtime/concurrency/embedded-overlay debugging. | Rejected |
| Option C: Core + 3 Companion Skills (`rust-gpui-guardrails`, `rust-gpui-design-system`, `rust-gpui-flutter-core`) | Split embedded Flutter-host / `gpui_overlays` guidance into a standalone third skill. | Separates embedded fork triggers, but adds a third top-level skill to every session when a 1-level on-demand reference inside `rust-gpui-guardrails` achieves the same token savings with one unified GPUI engineering trigger. | Rejected |

## Conflict Resolution & Stack/Fork Adaptation Contract

Every guardrail adapts to the project's resolved manifest without blocking valid user stacks:

1. **Manifest-first stack detection (`GPUI-DEP-01`):**
   - Inspect `Cargo.toml`, `Cargo.lock`, workspace `[patch]` tables, and `cargo metadata --frozen` / `cargo tree -d` before writing code or flagging dependency issues.
   - Supported first-class configurations (never force migration between them):
     - **Pure `gpui` + `gpui_platform`** (upstream `0.3.x` / `main`)
     - **`gpui-kit`** (umbrella crate re-exporting `gpui`, `base`, `component`, `assets`, `platform`; note upstream `gpui-kit` may track GPUI `main` APIs such as `ScrollDelta::Pages` / `BgraImage` rather than crates.io `0.3.0`)
     - **`gpui` + standalone `gpui-component` / `gpui-base`**
     - **`gpui-fast` backend** (`default-features = false` + explicit layers)
     - **Embedded / overlay forks such as `brunoulis/gpui_overlays` (`paceforge/main`)** consumed via `git` / `path` / `[patch]` alongside a Flutter host process
   - What **is** blocked: accidental duplicate/mismatched `gpui` crate versions in `Cargo.lock` (`cargo tree -d`), unintentional `gpui-pre` feature unification when `gpui-fast` is intended, unapproved copying of GPL-3.0 `zed/ui` or `zed/theme` source into permissive/proprietary crates, and undocumented forks lacking rationale/upstream tracking.
2. **Surface-scoped `Root` (`GPUI-ARCH-01`):**
   - Mount **one `Root` per GPUI window or GPUI-hosted surface** when using `gpui-kit` / `gpui-component` overlays—never per page/tab inside one window, never assuming GPUI owns the sole OS window in a Flutter host, and never forcing `Root` onto bare `WindowKind::Overlay` HUDs that do not use component overlays.
3. **Theme-system agnostic tokens (`GPUI-DESIGN-01`):**
   - Require semantic design tokens from the project's active theme (`cx.theme()` in `gpui-kit` / `gpui-component`, or the project/fork's equivalent token layer) rather than hardcoded hex/rgb/hsla literals or arbitrary `px(...)` values in standard desktop app layouts. Deliberate transparent HUD/telemetry canvases (`WindowKind::Overlay`) follow explicit pixel/geometry contracts (including `paint_antialiased_rect` / `paint_antialiased_outline` for fractional borders) rather than desktop form-chrome rules.
4. **Embedded Flutter-host & `gpui_overlays` fork contract (`GPUI-EMBED-01` / `GPUI-OVERLAY-01`):**
   - Grounded directly in `brunoulis/gpui_overlays` branch `paceforge/main` (inspected at commit `6c6c734`, `PACEFORGE_PATCHES.md` patches P0–P14, `crates/gpui/examples/overlay.rs`, and `crates/gpui/src/`):
     - **Verified fork APIs (source-checked at `6c6c734`):**
       - `gpui::platform_panic_boundary<R>(fallback: impl FnOnce() -> R, f: impl FnOnce() -> R) -> R`
       - `gpui::platform_poisoned() -> bool`
       - `gpui::set_platform_panic_hook(hook: impl Fn(&PlatformPanic) + Send + Sync + 'static)`
       - `gpui::ApplicationHandle` (embedded host handle; `ApplicationHandle::update`)
       - `gpui::overlay::{OverlayOptions, OverlayPresentation, TaskbarPresence}` + `WindowKind::Overlay(OverlayOptions { taskbar, presentation })` + `WindowBackgroundAppearance::Transparent`
       - `Window::set_input_region(&self, region: Option<&[Bounds<Pixels>]>)`
       - `Window::request_early_frame(&self)`
       - `Window::paint_antialiased_rect(...)` and `Window::paint_antialiased_outline(...)`
     - **Panic boundary & permanent poisoning:** host calls into GPUI (`ApplicationHandle::update`, macOS GCD main-queue closures) sit outside GPUI's internal boundary and can abort Flutter across `extern "C"` (`dispatch2`). Route host calls through GPUI's foreground executor or wrap in `gpui::platform_panic_boundary(fallback, f)`. Once `gpui::platform_poisoned()` is `true` or the `gpui::set_platform_panic_hook` callback fires, **stop calling GPUI permanently** until process restart (poisoning is process-wide and irreversible). Never call GPUI from inside `set_platform_panic_hook`. Never use `panic = "abort"` when relying on `platform_panic_boundary`.
     - **Embedded shutdown & task liveness:** close all GPUI windows before dropping `ApplicationHandle`. Never `.await` or `block_on` a plain `Task` that may outlive a dropped `App` (panics with `"Task polled after completion"`, poisoning GPUI or aborting Flutter); use **`.fallible()`** (returns `None` on cancellation). Remember user `Drop` impls on Windows run on the host thread outside the panic boundary.
     - **Host process isolation:** never call `set_app_identity` inside a foreign host process (overwrites the host's Windows `AppUserModelID`). Account for process-wide `timeBeginPeriod(1)` and, when disabling `windows-manifest`, ensure the host `.exe` manifest declares Common Controls v6 and DPI `PerMonitorV2`.
     - **Always-on-top click-through overlays (`WindowKind::Overlay`):** configure `OverlayOptions { taskbar, presentation }` and `WindowBackgroundAppearance::Transparent` (supported on macOS and Windows; rejected on Linux/web/iOS). Control click-through with `window.set_input_region(Some(&[]))` (locked), `Some(&[bounds])` (partial interactive), or `None` (unlocked). Start window move/resize (`window.start_window_move()` / `window.start_window_resize(edge)`) inside `on_mouse_down` (not `on_mouse_move`, since drag state clears before mouse-down). Overlays are non-activating and never throttled while inactive.
     - **Low-latency push-driven redraws, Metal resources & CPU hygiene (P10–P13):** pair `OverlayPresentation::Immediate` (`displaySyncEnabled = false` on macOS `CAMetalLayer`; Windows already uses `Present(0, ...)`) with `window.request_early_frame()` right after pushing data + `cx.notify()` (neither alone captures the latency drop, and neither helps when calling `request_animation_frame()` every frame). Compare the formatted display model (`PartialEq`) before calling `cx.notify()` so unchanged overlays stay idle and do not wake the display link. Note P12 Metal architecture: `gpui_renderer_metal` shares one `DeviceState` per renderer context with a 512-command-buffer queue (avoiding main-thread stalls across 20+ overlays) and overlays allocate 2 drawables instead of 3, while the glyph atlas intentionally stays per-window. Use `window.paint_antialiased_rect` / `paint_antialiased_outline` (P13, blur-free `Shadow` shader) for Direct2D-style fractional edges instead of tessellating `Path`s.
     - **Cross-target build/test caveats & `gpui-fast` note:** on macOS without the Metal Toolchain installed, build/test with `--features gpui_platform/runtime_shaders`; Windows manifest builds require `llvm-rc` in `PATH` (or `--no-default-features` / `cargo xwin` from macOS); `gpui_visual_tests` needs its gitignored CJK font downloaded via `crates/gpui_visual_tests/fonts/fetch-cjk-font.sh` per worktree; on GPUI `main` / `paceforge/main`, tests deliver frames manually (`run_frame`, `run_until_parked_with_frame`); never treat macOS `cargo xwin` cross-compilation as Windows visual/DirectComposition/HLSL QA. For `gpui-fast` (when used via `gpui-kit` with `default-features = false` + explicit layers, ensuring no dependency unifies `gpui-pre`), note that subtree reuse requires explicit `cx.notify()` / `cx.refresh_windows()` whenever untracked external state changes, and list-item layer caching (`LIST_LAYERS`) stays disabled by design.
     - **External state invalidation & dual-side verification:** any Flutter-owned or `rust-i18n` state change outside GPUI's reactive graph must trigger explicit `cx.notify()` / `cx.refresh_windows()`. Verify Rust/GPUI and Flutter host sides separately (coordinating with `flutter-rust-and-ffi` when installed).

## Master Guardrail Catalog (Negative Polarity + Verification Tier)

| Rule ID | Severity | Verification Tier | Normative Prohibition / Contract |
| --- | --- | --- | --- |
| `GPUI-API-01` | P0 Blocker | `Enforced` (`cargo check`) + `Review` | Never invent GPUI/component/fork methods, traits, or signatures by analogy with React, CSS, Flutter, or another GPUI version; verify against resolved source in `Cargo.lock`/fork (or `gpui-kit.com/component/{name}.md` for upstream `gpui-kit`). |
| `GPUI-DEP-01` | P0 Blocker | `Enforced` (`cargo tree -d`, `cargo deny`) + `Review` | Never introduce duplicate/mismatched `gpui` versions alongside `gpui-kit` or accidentally unify `gpui-pre` over `gpui-fast`, and never copy GPL-3.0 `zed/ui` or `zed/theme` source into permissive/proprietary crates without explicit approval. Respect declared pure `gpui`, `gpui-kit`, `gpui-component`, or `gpui_overlays`/custom forks. |
| `GPUI-STATE-01` | P0 Blocker | `Test` + `Review` | Never re-enter `entity.update()` or read the same `Entity<T>` handle inside its own update closure, and never use an outer borrowed `cx`; operate on `this` / `&mut self`, use the shadowed inner `cx`, and defer tree/focus mutations with `cx.defer` / `cx.defer_in`. |
| `GPUI-STATE-02` | P0 Blocker | `Review` + `Test` | Never break `render()` purity: no `entity.update()`, `cx.notify()`, `cx.subscribe()`, `cx.observe()`, `cx.spawn()`, `focus()`, disk/network I/O, RPC, or full Markdown parsing inside `render()`, and no unrelated state mutation inside `prepaint()`. |
| `GPUI-ERR-01` | P0 Blocker | `Enforced` (Clippy) + `Test` | Never use `.unwrap()`, `.expect()`, or unchecked `cx.global::<T>()`/`remove_global::<T>()` on UI, I/O, network, subprocess, path tessellation (`path.build()`), atlas/texture lookup, or `WeakEntity`/`AsyncWindowContext` update paths; use `cx.try_global::<T>()` and handle `Result`/`Option`. |
| `GPUI-LIFE-01` | P0 Blocker | `Test` + `Review` | Never drop `Subscription` or `Task<T>` in a local variable; store them on the owning `Entity` (`_subscriptions`, `inflight_task: Option<Task<()>>`) or deliberately call `.detach()` / `.detach_and_log_err(cx)` only when work must outlive the view. |
| `GPUI-EMBED-01` | P0 Blocker | `Test` + `Review` | In embedded hosts (e.g., Flutter + `gpui_overlays`), never call GPUI from the host outside `platform_panic_boundary`/foreground executor, never keep calling GPUI after `platform_poisoned()`, never call GPUI inside `set_platform_panic_hook`, never drop `ApplicationHandle` with open GPUI windows, never await a plain `Task` that may outlive `App` (use `.fallible()`), never set `panic = "abort"` while relying on panic boundaries, and never call `set_app_identity` in a foreign host process. |
| `GPUI-ASYNC-01` | P1 High | `Review` + `Test` | Never run CPU-heavy work on `cx.spawn`/`cx.spawn_in` (UI thread), spawn raw `std::thread` bypassing GPUI executors, or capture strong `Entity<T>` in long-lived tasks/callbacks; dispatch compute via `cx.background_spawn`, bridge Tokio I/O via `gpui_tokio`, capture `WeakEntity<T>`, and discard stale results via monotonic `operation_id`. |
| `GPUI-ASYNC-02` | P1 High | `Review` + `Test` | Never call `cx.notify()` per message on high-frequency streams or grow unbounded buffers; drain bounded channels in batches (`try_recv()` after `recv_async().await`) with one `cx.notify()` per batch, compare formatted models (`PartialEq`) before notifying overlays, and cap growing buffers (e.g., bounded `VecDeque`). |
| `GPUI-OVERLAY-01` | P1 High | `Test` + `Review` | For `gpui_overlays` push-driven overlays, never use `OverlayPresentation::Immediate` without `window.request_early_frame()` (or combine with per-frame `request_animation_frame()`), never trigger move/resize in `on_mouse_move` instead of `on_mouse_down`, never omit `set_input_region` transitions for click-through/interactive modes, and never rely on `WindowKind::Overlay` on Linux/web/iOS where it is rejected. |
| `GPUI-ARCH-01` | P1 High | `Review` | Never mount multiple `Root` wrappers per GPUI window/surface, never import theme/component styling inside `gpui-base`, never create child entities inside `render()`, and never store data catalogs as `Vec<Entity<Row>>` (keep plain Rust structs + `SharedString` for retained text). |
| `GPUI-ID-01` | P1 High | `Test` + `Review` | Never derive `ElementId` from mutable list indices, translated labels, or UUIDs generated in `render()`, and never use `window.use_keyed_state` for domain data in virtualized lists. |
| `GPUI-FOCUS-01` | P1 High | `Test` + `Review` | Never create `FocusHandle` in `render()`, omit `.tab_stop(true)` on keyboard-reachable controls or `.track_focus(&self.focus_handle)` on the `key_context` element, let host and GPUI fight over focus/IME, or open modals without the 5-step focus protocol (save → focus first control → trap Tab/Shift+Tab → Escape top layer → restore saved or fallback). Use typed `Action` + `secondary-` bindings. |
| `GPUI-LIST-01` | P1 High | `Test` + `Review` | Never render large lists/tables/logs unvirtualized (`uniform_list`, `list` + `ListState`, or component virtual list/table), forget incremental `ListState` height invalidation on dynamic rows, or reset `ListState` per streaming token. |
| `GPUI-TEST-01` | P1 High | `Enforced` (`Cargo.toml`) + `Test` | Never enable `test-support` in production `[dependencies]` (keep in `[dev-dependencies]` only) and never use `std::thread::sleep` to wait/order work in GPUI tests; drive async via GPUI scheduler timers (`cx.background_executor().timer`), `run_until_parked()` / manual frame delivery (`run_frame` / `run_until_parked_with_frame` on GPUI `main`/fork), and `SEED`/`ITERATIONS`/`PENDING_TRACES=1`. |
| `GPUI-LAYOUT-01` | P2 Medium | `Review` | Never omit `.min_w_0()`/`.min_h_0()` on flex truncation/scroll containers, `.flex_shrink_0()` on icons/badges next to variable text, explicit inner rounding/clipping, or outward focus-ring clearance under `overflow_hidden()`. Use `paint_antialiased_rect`/`paint_antialiased_outline` when fractional subpixel edges are needed in `gpui_overlays`. |
| `GPUI-I18N-01` | P2 Medium | `Test` + `Review` | Never call `set_locale` (or mutate external host state) without notifying/refreshing windows, register `rust_i18n::extend!` after `gpui_kit::init(cx)`, concatenate translated fragments, measure text by character count instead of `TextSystem` shaping/wrapping, or skip RTL/font-fallback checks. |
| `GPUI-DESIGN-01` | P2 Medium | `Review` + optional lint | Never hardcode hex/rgb/hsla literals or arbitrary `px(...)` layout spacing in desktop app views; read semantic theme tokens (`cx.theme()` or fork equivalent) and `rem` helpers, reserve `primary` for default Enter commitment, `danger` for destructive actions, `Link` strictly for external URLs/email, and use specific object+verb copy. (Transparent HUD overlays follow deliberate-canvas geometry contracts.) |

## Skill Roster, Layout, and Content Architecture

### Suite Roster (3 Skills)

| Skill | Location | Scope |
| --- | --- | --- |
| `rust-engineering-guardrails` | Root (`SKILL.md`) | Core Rust engineering guardrails, modes, domain profiles, `rust-guardrails` auditor (`report`, `gate`, `rules`, `watch`, `bench-compare`), `scripts/run-guardrails.*`, `scripts/clean-cache.*`. Adds a concise `## Companion skills` section. |
| `rust-gpui-guardrails` | `skills/rust-gpui-guardrails/` | GPUI / GPUI Kit / `gpui-component` / `brunoulis/gpui_overlays` (embedded Flutter host & high-frequency overlays) engineering guardrails: P0 prohibitions, 1-level internal references, deterministic UI testing, and 4-phase incremental refactoring playbook. |
| `rust-gpui-design-system` | `skills/rust-gpui-design-system/` | Desktop-first visual & interaction design guardrails for GPUI / GPUI Kit / fork UIs: semantic tokens, `rem` scaling, control semantics, spatial rhythm, master-detail layout, states, copy discipline, and clear distinction from deliberate HUD canvases. |

### Directory Structure of Companion Skills

```text
skills/
├── rust-gpui-guardrails/
│   ├── SKILL.md                                   # ~95-115 lines (~1.7k tokens): P0 prohibitions (incl. embedded/fork panic boundary & stack check), 1-level routing table to 5 refs, verification gates
│   └── references/
│       ├── architecture-and-state.md              # <=2.6k tokens: Stack/fork detection (gpui / gpui-kit / gpui-component / gpui_overlays), GPUI-DEP-01/ARCH-01, RenderOnce vs Entity vs Element vs canvas, SharedString, Root & init order, ElementId, use_keyed_state, exhaustive matching & reuse keys
│       ├── async-and-performance.md               # <=2.6k tokens: Single-thread & double-lease prevention, render() purity, Subscription/Task/.fallible(), cx.spawn vs background_spawn, gpui_tokio, bounded channels + batching, operation_id, virtualization (uniform_list/list+ListState), PartialEq diff before notify, gpui-fast caveats, evidence-based perf measurement
│       ├── layout-focus-and-a11y.md               # <=2.6k tokens: Taffy flex/scroll/clipping traps, TextSystem & ImageCache, FocusHandle/tab_stop/track_focus/Actions/secondary-, 5-step modal/overlay protocol, AccessKit, rust-i18n/RTL/fonts, macOS/Windows/Linux X11/Wayland notes
│       ├── embedded-flutter-and-overlays.md       # <=2.6k tokens: Dedicated reference for Flutter-core embedded hosts & `brunoulis/gpui_overlays` (`paceforge/main`): ApplicationHandle lifecycle, platform_panic_boundary/platform_poisoned/set_platform_panic_hook, .fallible() tasks outliving App, WindowKind::Overlay/OverlayOptions/OverlayPresentation::Immediate + request_early_frame(), set_input_region() click-through/move/resize, paint_antialiased_rect/outline, no set_app_identity, Windows manifest/PerMonitorV2, Metal shared DeviceState & 2 drawables, dual-side Flutter+GPUI verification
│       └── testing-and-refactoring.md             # <=2.6k tokens: test-support in [dev-dependencies], #[gpui::test]/#[gpui_kit::test], run_until_parked() & manual frame delivery (run_frame/run_until_parked_with_frame), SEED/ITERATIONS/PENDING_TRACES/leak-detection, 5 regression scenarios, cross-target QA caveats (runtime_shaders, llvm-rc, CJK visual font, HLSL/Windows QA), 4-phase incremental audit & refactoring playbook + staged debt
└── rust-gpui-design-system/
    └── SKILL.md                                   # Self-contained (~130-165 lines): tokens over literals (cx.theme() / fork tokens, Hsla 0.0..=1.0), rem vs px, desktop-first ergonomics, Button vs Link, primary/danger/Badge/Alert discipline, Menu/Dropdown/Popover/Select/CommandPalette boundaries, inner-before-outer spacing, alignment spine, object+verb copy, HUD/overlay deliberate-canvas boundary, staged design-debt adoption
```

### Frontmatter Contract (Agent Skills Standard)
Every companion `skills/<name>/SKILL.md` must satisfy both the Agent Skills spec (`verify-repo.py`'s `SPEC_FRONTMATTER`) and `flutter-engineering-guardrails`'s suite contract:
- Allowed top-level keys only: `name`, `description`, `license`, `compatibility`, `metadata`, `allowed-tools`.
- `name`: exact match with folder name (`^[a-z0-9-]+$`).
- `description`: non-empty, 1..=1024 chars, folded (`>-`) or quoted, free of YAML-breaking unquoted `: ` or ` #`.
- `license: MIT`.
- `compatibility`: concise requirement note (Rust toolchain + project's resolved `gpui`/`gpui-kit`/`gpui-component`/`gpui_overlays` stack).
- `metadata`:
  - `version`: `"1.7.0"` (synced with root `SKILL.md`, `README.md`, `AGENTS.md`, `tools/rust-guardrails/src/report.rs`).
  - `family`: `"engineering-guardrails"`.
- Root `SKILL.md` **adds** `license: MIT` and `metadata.family: engineering-guardrails` (designer's call, matching `flutter-engineering-guardrails/SKILL.md` and staying strictly within `SPEC_FRONTMATTER`), preserves `metadata.hermes.tags`, and bumps `version: 1.7.0`. `verify-repo.py` enforces `SPEC_FRONTMATTER`, `license: MIT`, `metadata.family: engineering-guardrails`, and version parity uniformly across root and all companion skills.
- **Code examples discipline (designer's call):** only include concrete Rust snippets for APIs directly verified in `brunoulis/gpui_overlays` (`paceforge/main` `6c6c734`) or stable standard GPUI patterns; for `gpui-kit` or version-sensitive APIs where upstream `0.3.x` and `main` diverge, state the normative contract and cite `GPUI-API-01` (verify against resolved `Cargo.lock`/source) rather than publishing brittle unverified snippets.

## Distribution, Validation, CI, and Versioning

### 1. Installers (`install.sh` and `install.ps1`)
Port the multi-skill suite mechanics from `flutter-engineering-guardrails`:
- Declare `CORE_SKILL="rust-engineering-guardrails"`, `COMPANION_SKILLS="rust-gpui-guardrails rust-gpui-design-system"`, `ALL_SKILLS="$CORE_SKILL $COMPANION_SKILLS"` (and `$CoreSkill`, `$CompanionSkills`, `$AllSkills` in `install.ps1`).
- **Default behavior:** install all 3 skills into `.agents/skills/<skill>/` and create symlinks / Windows NTFS directory junctions (or `--copy` / `-Copy`) for all detected harnesses (or `--agent` / `--all`).
- **New flags & env vars:**
  - `--core-only` / `-CoreOnly` (`RUST_RAILS_CORE_ONLY`): install/uninstall only `rust-engineering-guardrails`.
  - `--skill <csv>` / `-Skill <csv>` (`RUST_RAILS_SKILLS`): install/uninstall specific skills (conflicts with `--core-only`).
  - `--list-skills` / `-ListSkills`: print core + companion skills and exit 0.
- **Core payload isolation:** when copying the core skill payload (`rust-engineering-guardrails`), **exclude `skills/`** so companion skills are installed only as sibling folders, never nested inside the core folder.
- **Tool flags scoping:** `--with-tool` / `-WithTool` and `--clean-cache` / `-CleanCache` operate only when `rust-engineering-guardrails` is part of the selected skill set.
- **Uninstall:** `--uninstall` / `-Uninstall` removes only managed directories (`.install-manifest`) and managed symlinks/junctions matching the selected skills (all 3 by default).
- **PowerShell 5.1 parity:** ensure `install.ps1` parses cleanly under Windows PowerShell 5.1 rules (per `docs/pitfalls.md`).

### 2. Validator (`.github/scripts/verify-repo.py`)
Extend `verify-repo.py` with `check_companion_skills()` (modeled on `flutter-engineering-guardrails`, fixing its `ps_set` diff bug and preserving Rust's `SPEC_FRONTMATTER` check):
- Discover all `skills/*/SKILL.md` folders.
- Validate folder name (`^[a-z0-9-]+$`), `SPEC_FRONTMATTER` keys only, `name == folder`, `description` length 1..=1024 without unquoted `: ` or ` #`, `license == MIT`, `metadata.version == root`, `metadata.family == engineering-guardrails`.
- Validate **self-containment**: every relative Markdown link inside `skills/<name>/**/*.md` must resolve inside `skills/<name>/` (zero escaping links). Existing `check_markdown_links()` continues checking that every target path and `#anchor` exists.
- Validate **installer roster parity**: exact set equality between `skills/` directories, `COMPANION_SKILLS` in `install.sh`, and `$CompanionSkills` in `install.ps1`.
- Support both quoted (`"1.7.0"`) and unquoted (`1.7.0`) `metadata.version` parsing cleanly.

### 3. CI (`.github/workflows/skill-ci.yml`)
Expand the POSIX and Windows installer smoke tests (keeping one command per Windows step per `docs/pitfalls.md`) to verify:
- `--list-skills` / `-ListSkills`
- Default 3-skill install (`--all --with-tool`) creates canonical dirs + harness links for all 3 skills, promotes `bin/rust-guardrails`, cleans `target/`, and does **not** nest `skills/` inside the core skill dir.
- Default `--uninstall` removes all 3 managed skills and links.
- `--core-only` / `-CoreOnly` installs only `rust-engineering-guardrails`.
- `--skill rust-gpui-guardrails` / `-Skill rust-gpui-guardrails` installs only the requested companion skill cleanly (including its internal `references/`).

### 4. Core Documentation & Cross-References
- Root `SKILL.md`: bump `version: 1.7.0`; add concise `## Companion skills` listing `rust-gpui-guardrails` and `rust-gpui-design-system`.
- `references/native-layout.md`: add one short pointer noting `rust-gpui-guardrails` and `rust-gpui-design-system` when the native UI uses GPUI, GPUI Kit, or `gpui_overlays`.
- `README.md`, `INSTALL.md`, `AGENTS.md`: update skill badge/version to `1.7.0`, document the 3-skill suite, `--core-only` / `--skill` / `--list-skills`, and companion-skill maintenance row in `AGENTS.md`.
- `tools/rust-guardrails/src/report.rs`: update `"skillVersion"` from `"1.6.0"` to `"1.7.0"` and verify with `cargo fmt --check`, `cargo test` (default + `--no-default-features`), and `cargo clippy` (default + `--no-default-features`).

## What Is Left to the Builder

- Exact prose wording, concise code examples, and Markdown tables inside the 2 companion skills and 5 internal reference files (keeping each file within its target token budget and maintaining negative polarity + honest verification labels).
- Internal helper decomposition in `install.sh`, `install.ps1`, and `.github/scripts/verify-repo.py`.
- Exact smoke-test shell/PowerShell assertions and local verification execution sequence.
