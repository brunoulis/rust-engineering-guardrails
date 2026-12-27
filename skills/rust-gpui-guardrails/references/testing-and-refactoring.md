# Testing, Debugging, Cross-Target QA, and Refactoring Playbook

Use this reference when writing GPUI tests, debugging flaky async/scheduler behavior, checking for leaked entities, verifying cross-target builds, or auditing/refactoring an existing GPUI codebase.

## Deterministic GPUI Testing (`GPUI-TEST-01` — P1 · `Enforced` (`Cargo.toml`) + `Test`)

- **Keep `test-support` strictly in `[dev-dependencies]`.** Never enable `test-support` in production `[dependencies]`.
- **Never use `std::thread::sleep` to wait for or order work in GPUI tests.** Drive async logic deterministically through `#[gpui::test]` or `#[gpui_kit::test]` with `TestAppContext` / `VisualTestContext`:
  - Schedule delays with `cx.background_executor().timer(duration)`.
  - Advance virtual time with `cx.advance_clock(duration)`.
  - Drain ready tasks with `cx.run_until_parked()`.
  - Never mutate fixtures or weaken assertions to make a flaky scheduler test pass—reproduce with `SEED` instead.

### Manual Frame Delivery on GPUI `main` / `paceforge/main`

GPUI `main` (and `brunoulis/gpui_overlays` `paceforge/main`, plus `gpui-kit` tracking it) no longer redraws automatically during `run_until_parked()`. Deliver ticks explicitly:

| Helper (verified in `test_context.rs`) | Behavior |
| --- | --- |
| `cx.run_until_parked()` | Drains ready tasks without delivering display ticks or advancing time. |
| `cx.run_frame() -> bool` | Delivers one display tick to each scheduled window (does not drain tasks or advance time). |
| `cx.run_until_parked_with_frame()` | Drains ready tasks, delivers one display tick if scheduled, then drains tasks started by it. |
| `cx.set_asset_source(assets)` (P8) | Replaces the test app's `AssetSource` during setup (before any window draws an asset) so SVG icons load like production. |

For pixel-level assertions without a screen, configure `TestAppContext::builder().with_renderer_factory(...)` and call `open_headless_window` + `capture_screenshot` (or use `VisualTestAppContext` with `gpui_platform/test-support` for real native offscreen rendering).

## Deterministic Debugging and Leak Checks

| Env Var / Feature | Purpose |
| --- | --- |
| `SEED=<n>` | Reproduces an exact deterministic task interleaving. |
| `ITERATIONS=<n>` | Runs randomized schedule permutations across `<n>` seeds to flush out races. |
| `PENDING_TRACES=1` | Prints traces for tasks still pending when a test hangs or shuts down. |
| `DEBUG_SCHEDULER=1` | Emits scheduler decision diagnostics when ordering is unclear. |
| `GPUI_HEADLESS=1` | Forces headless execution where supported by the project/CI. |
| `leak-detection` feature or `GPUI_LEAK_DETECTION=1` + `LEAK_BACKTRACE=1` | Detects leaked entities at teardown and captures allocation backtraces. Pair with `WeakEntity::assert_released` in lifecycle tests. |

## Five Mandatory Regression Scenarios

Cover the scenarios that apply to the changed UI surface:

1. **Unrelated redraw mid-interaction:** trigger an unrelated `cx.notify()` while scrolling, selecting text, dragging, or composing IME; assert viewport offset, selection, drag, and composition stay intact.
2. **View close with inflight task:** start async work, close the window/drop the view before completion, advance clock and pump frames; assert zero panics, zero leaks (`WeakEntity::assert_released`), and clean `.fallible()` cancellation if embedded.
3. **Cancellation & rapid session switch:** launch request A, immediately switch context or cancel and launch request B, resolve A after B; assert `operation_id` discards A and UI shows only B.
4. **Full overlay focus cycle:** open modal/popover, confirm prior focus saved and first enabled control focused, verify `Tab`/`Shift+Tab` stays trapped, press `Escape` to close only the top layer, and assert focus restores to the saved handle (or stable fallback if gone).
5. **Offscreen/native visual & screen-reader check:** render key states/DPI/locales with `VisualTestAppContext` or `capture_screenshot` and inspect output; separately verify assistive tech announcements (VoiceOver / Narrator / NVDA / Orca) on a native build.

## Cross-Target Build and QA Caveats

- **macOS without Metal Toolchain:** pass `--features gpui_platform/runtime_shaders` to build and run tests. (When Metal Toolchain is installed, the flag is unnecessary.)
- **Windows manifest builds from macOS:** default `windows-manifest` requires `llvm-rc` in `PATH`. Without it, check manifest-free builds (`--no-default-features`) or use `cargo xwin` for MSVC C headers (plain `cargo check --target x86_64-pc-windows-msvc` fails on crates such as `alloca` without MSVC headers).
- **CJK font in `gpui_visual_tests`:** the font is gitignored—run `crates/gpui_visual_tests/fonts/fetch-cjk-font.sh` in each worktree before running visual font/invariant tests.
- **Cross-compilation is never visual QA:** compiling Windows targets on macOS via `cargo xwin` does **not** compile/verify HLSL via `fxc`, DirectComposition vs `GPUI_DISABLE_DIRECT_COMPOSITION=1`, 240 Hz vsync pacing (P14), or live OS click-through/non-activation behavior. Record those as pending Windows QA.

## 4-Phase Incremental Audit and Refactoring Playbook

When cleaning up or refactoring an existing GPUI codebase, proceed in small verified commits/batches rather than a big-bang rewrite:

1. **Phase 0 — Baseline & characterization:** run `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo tree -d`. Capture a failing regression or characterization test for every bug you intend to fix.
2. **Phase 1 — P0 safety & lifecycles:** fix `GPUI-API-01` mismatches, `GPUI-DEP-01` duplicates/license issues, `GPUI-STATE-01` double-leases, `GPUI-STATE-02` impure `render()`/`prepaint()`, `GPUI-ERR-01` panics, `GPUI-LIFE-01` dropped `Task`/`Subscription`s, and `GPUI-EMBED-01` panic boundaries + `.fallible()` tasks.
3. **Phase 2 — Architecture & throughput:** enforce downward layer deps and single `Root` per window/surface (`GPUI-ARCH-01`), stabilize `ElementId`s (`GPUI-ID-01`), move heavy work to `background_spawn` / `gpui_tokio` with `WeakEntity` + `operation_id` (`GPUI-ASYNC-01`), batch bounded channels + `PartialEq` overlay diffing (`GPUI-ASYNC-02`), and virtualize large lists (`GPUI-LIST-01`).
4. **Phase 3 — Layout, focus, i18n, a11y, and design tokens as staged debt:** fix clipping/scroll traps (`GPUI-LAYOUT-01`), complete the 5-step modal protocol and `secondary-` actions (`GPUI-FOCUS-01`), fix `rust-i18n` refresh/RTL/font order (`GPUI-I18N-01`), align AccessKit attributes, and migrate hardcoded colors/pixels to semantic tokens incrementally (`rust-gpui-design-system` when installed).
