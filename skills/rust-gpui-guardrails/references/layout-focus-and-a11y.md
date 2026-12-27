# Layout, Text, Focus, Modals, Accessibility, and i18n

Use this reference when diagnosing clipping, overflow, broken scrolling, blurry/mismeasured text, keyboard/focus bugs, modal traps, localization issues, or platform differences across macOS, Windows, and Linux.

## Taffy Flexbox/Grid and GPUI Painting Traps (`GPUI-LAYOUT-01` — P2 · `Review`)

GPUI lays out elements via Taffy, which differs from browser CSS defaults in several ways that silently clip or overflow UI:

| Trap | Failure Symptom | Normative Prohibition |
| --- | --- | --- |
| Flex shrink minimum | Truncated labels or scroll containers push past parent edge | Never omit `.min_w_0()` on horizontal flex children or `.min_h_0()` on vertical flex/scroll containers that must shrink below intrinsic size. |
| Shrinking adornments | Icons, badges, avatars, or status dots squish beside long text | Never omit `.flex_shrink_0()` on fixed-size icons, badges, and leading/trailing controls beside variable-width text. |
| Unbounded scroll ancestor | Scroll area grows forever instead of scrolling, or header scrolls away | Never leave a scroll container without a bounded ancestor (`.flex_1().min_h_0()`), and never place fixed headers/footers inside the scroll container instead of as siblings. |
| Rounded parent clipping | Child backgrounds/images bleed squarely past rounded corners | Never rely on rounded parents to clip children automatically; apply explicit `.overflow_hidden()` or matching inner corner radii. |
| Outward focus ring clipping | Keyboard focus ring is sliced off on one or more sides | Never let `.overflow_hidden()` slice outward focus rings/shadows; reserve clearance padding inside the clip container or draw an inward focus ring. |
| `canvas()` clipping | Custom vector/chart strokes paint over sibling panels | Never rely on `canvas()` bounds to auto-clip painted primitives; apply an explicit content mask/clip region whenever drawing can exceed bounds. |
| Fractional subpixel borders | `paint_quad` rounds edges to integer pixels (stair-stepping vs Direct2D) | Never use integer-snapped `paint_quad` for fractional subpixel edges on `gpui_overlays`; use `window.paint_antialiased_rect` / `window.paint_antialiased_outline` (see `embedded-flutter-and-overlays.md`). |

## `TextSystem` and `ImageCache`

- **Never estimate text width by character count** (`len() * avg_px`), **never use `width()` as full ink bounds** (glyph overhangs/italics/strokes extend past advance width), and **never treat `font_size` as line height**.
- Measure text with `TextSystem` using the **actual font, weight, features, and scale factor**. Reuse the exact same shaped/measured metrics across layout measurement, caret placement, hit-testing, and painting.
- **Images:** decode/retain raster assets through an LRU `ImageCache` (backed by `RenderImage`) rather than re-decoding on every frame or caching images in an unbounded `HashMap`. Check `ImageCache` eviction behavior and handle missing/failed loads without panicking (`GPUI-ERR-01`).

## Focus, Keyboard, and Actions (`GPUI-FOCUS-01` — P1 · `Test` + `Review`)

- **Never create a `FocusHandle` inside `render()`.** Allocate `FocusHandle` once in the `Entity` constructor/state (`cx.focus_handle()`). Creating it per frame drops focus on every redraw.
- **Keyboard reachability:** add `.tab_stop(true)` on every focusable custom control so `Tab` / `Shift+Tab` reaches it.
- **Key contexts:** place `.track_focus(&self.focus_handle)` on the **same element** that declares `.key_context(...)`; otherwise action bindings silently miss when focus enters the widget.
- **Container focus state:** use `self.focus_handle.contains_focused(window, cx)` (not only `is_focused`) when styling composite containers whose child holds focus.
- **Actions & cross-platform shortcuts:** define typed `Action` structs/enums and bind shortcuts using the **`secondary-`** modifier (`Cmd` on macOS, `Ctrl` on Windows/Linux) rather than hardcoding `cmd-` or `ctrl-` for cross-platform commands.
- **Disabled controls:** disabled buttons/inputs must block click, keyboard activation, focus-driven actions, and drag handlers—visual dimming alone is insufficient.
- **Embedded hosts:** define explicit focus and IME ownership between the foreign host (e.g., Flutter) and GPUI windows so neither steals focus or intercepts active IME composition unexpectedly.

## 5-Step Modal and Overlay Focus Protocol

Use the component library's `WindowExt` overlay helpers when available, or compose `deferred()` + `anchored()` + `.occlude()` + `.on_mouse_down_out(...)` explicitly. Never open a modal/dialog/popover without all 5 steps:

1. **Save** the previously focused `FocusHandle` before opening the overlay.
2. **Focus** the first enabled interactive control (or the dialog container if none exist) inside the overlay.
3. **Trap** `Tab` and `Shift+Tab` cycling strictly within enabled controls of the active top layer.
4. **Close top layer only** on `Escape` (never dismiss a parent modal or view underneath on the same keystroke).
5. **Restore** focus to the saved handle if it is still attached and valid, or fall back to a known stable focus target (never strand focus on a dropped node).

## Accessibility (AccessKit)

- Assign semantic roles, labels, and stable automation IDs (`accessibility_id` / `accessibility_label`, or `.role(...)` on `StatefulInteractiveElement`—verify exact builder names in resolved source per `GPUI-API-01`).
- Keep visual state and AccessKit state synchronized (expanded/collapsed, checked/toggled, disabled, selected, live value).
- Automated tree assertions verify wiring only; **never claim WCAG or screen-reader compliance without testing with native assistive tech** (VoiceOver on macOS, Narrator/NVDA on Windows, Orca on Linux).

## Internationalization, Fonts, and RTL (`GPUI-I18N-01` — P2 · `Test` + `Review`)

- **Deep-merge custom keys:** when using `rust-i18n`, register custom app keys in a namespace **outside** `gpui_component`, and invoke `rust_i18n::extend!` **before** `gpui_kit::init(cx)`.
- **Explicit refresh:** **never call `set_locale` without notifying/refreshing windows** (`cx.notify()` / `cx.refresh_windows()`), especially when `gpui-fast` or cached text layouts are active.
- **No string concatenation:** never concatenate translated sentence fragments (`t!("a") + " " + t!("b")`); use full parameterized message templates so word order and pluralization remain valid across locales.
- **Font fallback order:** call `add_fonts` **before** opening the first window, and verify missing-glyph fallbacks (including CJK/emoji scripts the product ships for).
- **RTL readiness:** express horizontal alignment and directional padding/icons with leading/trailing semantics where supported rather than assuming left-to-right; inspect mirrored layouts when RTL locales are supported.

## Platform Caveats (macOS / Windows / Linux X11 & Wayland)

| Area | Platform Constraint |
| --- | --- |
| Embedded `WebView` | On Linux, requires **X11 / XWayland** (native Wayland embedding limitations vary by backend). |
| `NativeMenu` | On Linux, `NativeMenu` falls back to a `Root`-hosted `PopupMenu`; ensure the window mounts `Root` if menus are used. |
| Transparent overlays (`WindowKind::Overlay`) | Supported on **macOS and Windows only** in `gpui_overlays`; rejected on Linux, web, and iOS. |
| IME / window placement | Wayland restricts client-controlled absolute positioning; avoid assuming `origin` placement works identically across X11, Wayland, macOS, and Windows. |
