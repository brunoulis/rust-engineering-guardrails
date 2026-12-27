---
name: rust-gpui-guardrails
description: >-
  Use when writing, reviewing, auditing, refactoring, testing, or debugging Rust
  desktop UIs built with gpui, gpui-kit, gpui-component, gpui-base, gpui-fast,
  or embedded overlay forks such as gpui_overlays on Flutter hosts. Covers
  entity state, async executors, virtualization, focus and accessibility, Taffy
  layout, panic boundaries, transparent click-through overlays, and
  deterministic GPUI testing.
license: MIT
compatibility: Rust toolchain; adapts to the project's resolved gpui, gpui-kit, gpui-component, gpui-fast, or custom/embedded fork (such as gpui_overlays).
metadata:
  version: "1.7.0"
  family: "engineering-guardrails"
---

# Rust GPUI Guardrails

Companion to `rust-engineering-guardrails` for native desktop UIs built with:

- **GPUI** (`gpui` + `gpui_platform`), **GPUI Kit** (`gpui-kit`), or standalone **`gpui-component` / `gpui-base`**.
- **`gpui-fast`** backends (`default-features = false` + explicit feature layers).
- **Embedded overlay forks** such as `brunoulis/gpui_overlays` (`paceforge/main`) inside a foreign host (e.g., Flutter).

Apply alongside core Rust ownership, error, and verification rules.
Never turn a read-only audit into unrequested source rewrites or stack migrations.

## Step 0 — Manifest-First Stack Check

Before writing code or flagging dependency issues, inspect:

1. `Cargo.toml` and `Cargo.lock` (exact resolved crates, features, git rev/branch).
2. Workspace `[patch]` tables (local forks, rationale comments, upstream tracking).
3. `cargo metadata --frozen` / `cargo tree -d` whenever dependencies or features change.

Supported first-class stacks (never block or force migration between them):

- **Pure `gpui` + `gpui_platform`** (upstream `0.3.x` or `main`).
- **`gpui-kit`** umbrella crate re-exporting `gpui`, `base`, `component`, `assets`, and `platform`.
  Note: upstream `gpui-kit` may track GPUI `main`, not crates.io `0.3.0`.
- **`gpui` + standalone `gpui-component` / `gpui-base`**.
- **`gpui-fast` backend** (`default-features = false` + explicit layers).
- **Git/path/`[patch]` forks** such as `brunoulis/gpui_overlays` (`paceforge/main`, inspected at `6c6c734`) embedded alongside a Flutter host.

## Non-Negotiable P0 Prohibitions

| Rule ID | Tier | Prohibition |
| --- | --- | --- |
| `GPUI-API-01` | `Enforced` (`cargo check`) + `Review` | Never invent GPUI, component, or fork methods, traits, or signatures by analogy with React, CSS, Flutter, or another GPUI version; verify against resolved source in `Cargo.lock`/fork (or upstream `gpui-kit` docs when using `gpui-kit`). |
| `GPUI-DEP-01` | `Enforced` (`cargo deny` when configured) + `Review` | Never introduce accidental duplicate or mismatched `gpui` versions (`cargo tree -d` inspects, not an exit-code gate), never unintentionally unify `gpui-pre` over `gpui-fast`, and never copy GPL-3.0 `zed/ui` or `zed/theme` source into permissive or proprietary crates without explicit approval. |
| `GPUI-STATE-01` | `Test` + `Review` | Never re-enter `entity.update()` or read the same `Entity<T>` inside its own update closure, and never reuse an outer borrowed `cx`; operate on `this` / `&mut self`, use the shadowed inner `cx`, and defer tree or focus mutations with `cx.defer` / `cx.defer_in`. |
| `GPUI-STATE-02` | `Review` + `Test` | Never break `render()` purity: no `entity.update()`, `cx.notify()`, `cx.subscribe()`, `cx.observe()`, `cx.spawn()`, `focus()`, disk/network I/O, RPC, or full Markdown parsing in `render()`, and no unrelated state mutation in `prepaint()`. |
| `GPUI-ERR-01` | `Enforced` (opt-in Clippy `unwrap_used`/`expect_used`) + `Review` + `Test` | Never use `.unwrap()`, `.expect()`, or unchecked `cx.global::<T>()` / `remove_global::<T>()` on UI, I/O, network, subprocess, `path.build()` tessellation, atlas/texture lookup, or `WeakEntity` / `AsyncWindowContext` update paths; use `cx.try_global::<T>()` and handle `Result` / `Option`. Default `cargo clippy --all-targets -- -D warnings` omits restriction lints and never flags unchecked `global`/`remove_global`. |
| `GPUI-LIFE-01` | `Test` + `Review` | Never drop `Subscription` or `Task<T>` in a local binding; store them on the owning `Entity` (`_subscriptions`, `Option<Task<()>>`) or deliberately call `.detach()` / `.detach_and_log_err(cx)` only when work must outlive the view. |
| `GPUI-EMBED-01` | `Test` + `Review` | In embedded hosts (e.g., Flutter + `gpui_overlays`), never call GPUI outside `platform_panic_boundary` or the foreground executor, never keep calling GPUI after `platform_poisoned()`, never call GPUI inside `set_platform_panic_hook`, never drop `ApplicationHandle` with open GPUI windows, never await a plain `Task` that may outlive `App` (use `.fallible()`), never set `panic = "abort"` while relying on panic boundaries, and never call `set_app_identity` in a foreign host process. |

## Verification Tiers

- **`Enforced`:** checked automatically by `cargo check`, configured Clippy lints (default or opt-in restriction lints), or `cargo deny` when configured (`cargo tree -d` is an inspection command, not an exit-code gate).
- **`Test`:** proven only with targeted `#[gpui::test]` / `#[gpui_kit::test]` or integration tests exercising the failure path.
- **`Review`:** requires reading source and runtime behavior; static checks alone cannot prove compliance.

## Reference Routing (1-Level)

Load only the reference file required by the task:

| Task Area | Reference | Covers |
| --- | --- | --- |
| Stack selection, layers, `Root`, entities, IDs, component APIs | [architecture-and-state.md](references/architecture-and-state.md) | Stack/fork matrix, `GPUI-DEP-01`, `GPUI-ARCH-01`, `GPUI-ID-01`, `RenderOnce` vs `Entity` vs `canvas` vs `Element`, `SharedString`, reuse keys |
| Closures, errors, tasks, executors, channels, lists, `gpui-fast` | [async-and-performance.md](references/async-and-performance.md) | `GPUI-STATE-01/02`, `GPUI-ERR-01`, `GPUI-LIFE-01`, `GPUI-ASYNC-01/02`, `GPUI-LIST-01`, `gpui-fast` caveats, perf evidence |
| Taffy layout, clipping, text, images, focus, modals, i18n, a11y | [layout-focus-and-a11y.md](references/layout-focus-and-a11y.md) | `GPUI-LAYOUT-01`, `TextSystem`, `ImageCache`, `GPUI-FOCUS-01`, 5-step modal protocol, AccessKit, `GPUI-I18N-01`, platform caveats |
| Flutter/foreign hosts, panic boundaries, transparent overlays | [embedded-flutter-and-overlays.md](references/embedded-flutter-and-overlays.md) | `GPUI-EMBED-01`, `GPUI-OVERLAY-01`, `gpui_overlays` (`paceforge/main` `6c6c734`) verified APIs, P10–P13 push/Metal/AA, dual-side QA |
| Tests, manual frame delivery, leak checks, refactoring | [testing-and-refactoring.md](references/testing-and-refactoring.md) | `GPUI-TEST-01`, `run_frame`, `SEED`/`PENDING_TRACES`, 5 regression scenarios, cross-target caveats, 4-phase playbook |

For desktop design tokens, `rem` scale, control semantics, spatial rhythm, and HUD-canvas boundaries, use the sibling `rust-gpui-design-system` skill when installed.

## Mandatory Verification Gates

Run the narrowest checks covering the edit and report raw status (`PASS` / `FAIL` / `UNVERIFIED` / `N/A`) with OS, target, and profile:

1. **Compile & lint:**
   - `cargo check` for the affected package/targets.
   - `cargo clippy --all-targets -- -D warnings`.
   - `cargo tree -d` whenever dependencies, features, or `[patch]` entries change.
2. **Deterministic tests:**
   - `#[gpui::test]` / `#[gpui_kit::test]` with `run_until_parked()`.
   - On GPUI `main` / `paceforge/main`, deliver frames manually via `run_frame()` or `run_until_parked_with_frame()`.
   - Add `--features gpui_platform/runtime_shaders` on macOS hosts without the Metal Toolchain.
3. **Dual-side checks (embedded):**
   - When GPUI runs inside Flutter or another host, verify the Rust/GPUI crate and the host integration separately.
4. **Native QA caveat:**
   - Headless tests, `cargo check`, and macOS `cargo xwin` cross-compiles never establish visual correctness, screen-reader announcements (VoiceOver / Narrator / NVDA / Orca), Windows HLSL/DirectComposition output, or live OS click-through behavior.
   - Keep unexecuted target-OS checks explicitly marked pending rather than passing.
