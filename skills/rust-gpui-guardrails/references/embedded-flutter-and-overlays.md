# Embedded Flutter Hosts and Transparent Overlays (`gpui_overlays`)

Load this reference when GPUI runs **embedded inside Flutter (or another foreign host process)** or renders always-on-top transparent click-through overlays using **`brunoulis/gpui_overlays`** (`paceforge/main`). APIs and snippets below were verified directly against `brunoulis/gpui_overlays` commit `6c6c734` (`PACEFORGE_PATCHES.md` patches P0–P14, `crates/gpui/src/platform/panic_boundary.rs`, `crates/gpui/src/platform/overlay.rs`, `crates/gpui/src/app.rs`, and `crates/gpui/examples/overlay.rs`). Re-verify with `GPUI-API-01` if your lockfile pins a different commit.

## Panic Boundary and Permanent Poisoning (`GPUI-EMBED-01` — P0 · `Test` + `Review`)

Host calls into GPUI (`ApplicationHandle::update` or closures queued onto macOS's GCD main queue) run **outside** GPUI's internal panic boundary. An uncaught panic there unwinds into the host or aborts Flutter across `dispatch2`'s `extern "C"` trampoline.

Verified fork APIs:

```rust
pub fn platform_panic_boundary<R>(fallback: impl FnOnce() -> R, f: impl FnOnce() -> R) -> R
pub fn platform_poisoned() -> bool
pub fn set_platform_panic_hook(hook: impl Fn(&PlatformPanic) + Send + Sync + 'static)
```

- **Route every host→GPUI call** either through GPUI's foreground executor (whose tasks run inside the boundary) or wrap it explicitly in `gpui::platform_panic_boundary`:

```rust
if gpui::platform_poisoned() {
    return;
}
gpui::platform_panic_boundary(
    || (),
    || {
        // Use `try_update` (returns `Result<R, AppAccessError>`) rather than
        // `update` (returns `R` and panics on shutdown or conflicting borrow).
        if let Err(err) = app_handle.try_update(|cx| {
            // push host state, compare PartialEq, notify view
        }) {
            log::warn!("GPUI update skipped: {err:?}");
        }
    },
);
```

- **Poisoning is process-wide and irreversible:** once `gpui::platform_poisoned()` returns `true` or the panic hook fires, **permanently stop calling GPUI** until process restart. Restarting the thread or re-running `Application` does not revive it. On Windows, `run` hides the GPUI thread's windows and returns after poisoning.
- **Never call GPUI inside `set_platform_panic_hook`.** The hook executes synchronously on whichever thread panicked (possibly inside an OS callback). Hand `PlatformPanic { message, location }` to the host over a non-blocking channel and return.
- **Never set `panic = "abort"`** in profiles that rely on `platform_panic_boundary`; `catch_unwind` has no effect under abort.

## Embedded Shutdown and Task Liveness (P9)

- **Always close all GPUI windows before dropping `ApplicationHandle`.** Dropping the last handle with open windows is unverified and unsafe. Dropping `ApplicationHandle` only releases its reference; request shutdown with `App::quit` and let the platform process it first.
- **Use `.fallible()` for any `Task` that may outlive `App`.** Since P9, queued window-close work left when `App` drops is cancelled safely instead of running. However, calling `.await` or `block_on` on a plain `Task` from a dropped `App` panics with `"Task polled after completion"`:
  - Inside a GPUI task, the boundary catches it and **poisons GPUI permanently**.
  - On host code outside the boundary, it unwinds into the host or aborts Flutter.
  - `.fallible()` turns cancellation into `None` without panicking.
- **Windows `Drop` runs without the panic boundary:** dropping `App` invokes user `Drop` impls on the host thread outside `platform_panic_boundary`. Only a **Rust caller** can `catch_unwind` a `Drop` panic; unwinding across an `extern "C"` FFI boundary (e.g., Flutter) aborts / is UB, and a double panic aborts the process.

## Foreign Host Process Hygiene

- **Never call `set_app_identity`** inside a foreign host process—it overwrites the host's process-wide Windows `AppUserModelID`.
- **Process-wide timer resolution:** `timeBeginPeriod(1)` affects the entire host process for as long as GPUI holds it.
- **Windows manifest:** when disabling the `windows-manifest` feature, the **host `.exe` manifest** must declare **Common Controls v6** and DPI awareness **`PerMonitorV2`**.
- **Focus, IME, and external state:** explicitly arbitrate which surface owns keyboard focus and IME composition. Whenever Flutter-owned state or `rust-i18n` locale changes outside GPUI's reactive graph, trigger `cx.notify()` / `cx.refresh_windows()` explicitly.

## Always-On-Top Transparent Overlays (`GPUI-OVERLAY-01` — P1 · `Test` + `Review`)

Configure overlays with `WindowKind::Overlay(OverlayOptions { taskbar, presentation })` and `WindowBackgroundAppearance::Transparent`:

- **Platform support:** supported on **macOS and Windows only**; Linux, web, and iOS reject overlays (`OverlayNotSupportedError`).
- **Non-activating & unthrottled:** overlays float above normal and full-screen windows, never become the key/active window, and are never frame-throttled while inactive.
- **Click-through modes** via `window.set_input_region(...)`:
  - `Some(&[])` — locked (all pointer input passes through to underlying apps).
  - `Some(&[button_bounds])` — partial interactive (only listed logical-coordinate `Bounds<Pixels>` capture input; drags begun inside stay grabbed until mouse release).
  - `None` — unlocked (whole overlay receives input for dragging/resizing).
- **Move and resize in `on_mouse_down`, never `on_mouse_move`:** drag state clears before mouse-down fires, so invoke `window.start_window_move()` or `window.start_window_resize(edge)` directly in the `on_mouse_down` handler.

Verified pattern adapted from `crates/gpui/examples/overlay.rs`:

```rust
let opts = WindowOptions {
    kind: WindowKind::Overlay(OverlayOptions {
        taskbar: TaskbarPresence::Hidden, // or Grouped on Windows
        presentation: OverlayPresentation::Immediate, // push-driven overlays
    }),
    window_background: WindowBackgroundAppearance::Transparent,
    titlebar: None,
    ..Default::default()
};

// Inside on_mouse_down(MouseButton::Left, ...):
match edge_at(event.position, window) {
    Some(edge) => window.start_window_resize(edge),
    None => window.start_window_move(),
}
```

### Push-Driven Low Latency (P10 + P11), Metal (P12), and Antialiasing (P13)

- **Pair `OverlayPresentation::Immediate` with `window.request_early_frame()`:**
  - `Immediate` sets `displaySyncEnabled = false` on macOS `CAMetalLayer`; Windows already presents with sync interval `0` (`Present(0, ...)`), so `Synced` and `Immediate` behave identically there.
  - Call `window.request_early_frame()` right after pushing new data and calling `cx.notify()`. Neither flag alone achieves the latency drop (macOS ProMotion 120 Hz lab measurements in `PACEFORGE_PATCHES.md` are single-host observations, not universal guarantees).
  - **Never pair these expecting gains with continuous `request_animation_frame()` loops:** a window already presenting every tick gains nothing from early frames.
  - Early-frame tasks run on the platform executor (not `App`'s executor), so after `App` drops their `update` safely fails and logs like a display-link tick.
- **CPU hygiene with `PartialEq`:** compare the **formatted display model (`PartialEq`)** before calling `cx.notify()`. Unchanged overlays then neither paint nor wake the display link.
- **Metal resource architecture (P12):** `gpui_renderer_metal` shares one `DeviceState` per renderer context with a **512-command-buffer queue** (preventing main-thread stalls with 20+ busy overlays); overlays allocate **2 drawables** instead of 3, and the glyph atlas intentionally stays **per-window**.
- **Fractional edges (P13):** prefer `window.paint_antialiased_rect` and `window.paint_antialiased_outline` (blur-free `Shadow` shader) over tessellating `Path`s when Direct2D-style subpixel edges are required.

## Dual-Side Verification Contract

When running inside a Flutter host (coordinate with `flutter-rust-and-ffi` if installed), report **both sides separately** (`PASS` / `FAIL` / `UNVERIFIED` / `N/A`):

1. **Rust / GPUI side:** `panic_boundary`, `input_region`, overlay lifecycle, `cargo check`/`clippy`/`test`, and manual frame delivery tests.
2. **Flutter host side:** startup/shutdown order, window close before `ApplicationHandle` drop, `platform_poisoned()` circuit breaker, focus/IME arbitration, and live OS click-through checks (macOS Spaces/fullscreen + Windows DirectComposition vs `GPUI_DISABLE_DIRECT_COMPOSITION=1`).
