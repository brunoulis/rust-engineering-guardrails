---
name: rust-gpui-design-system
description: >-
  Use when designing, building, or reviewing desktop UI screens, themes,
  spacing, typography, controls, or copy in GPUI, GPUI Kit, gpui-component, or
  custom Rust desktop theme layers. Distinguishes standard desktop app chrome
  from transparent WindowKind::Overlay HUD canvases.
license: MIT
compatibility: Rust toolchain; adapts to gpui-kit, gpui-component, pure gpui, or custom/embedded theme layers (such as gpui_overlays).
metadata:
  version: "1.7.0"
  family: "engineering-guardrails"
---

# Rust GPUI Design System

Desktop-first visual and interaction guardrails for Rust UIs built with `gpui-kit`, `gpui-component`, pure `gpui`, or custom/Flutter-hybrid theme layers.
Apply alongside `rust-engineering-guardrails` and `rust-gpui-guardrails`.
Never turn a design or UI review into an unrequested stack rewrite or component-library migration.

## 1. Scope & Stack Adaptation

Inspect `Cargo.toml` and `Cargo.lock` before applying theme or component APIs (`GPUI-API-01`: verify exact method and field names against the resolved crate or fork source rather than guessing from React, CSS, or Flutter).

| Surface Kind | Governed By | Boundary Rule |
| --- | --- | --- |
| **Desktop application chrome** (settings, inspectors, forms, tables, toolbars, dialogs) | This skill (`GPUI-DESIGN-01`, `GPUI-LAYOUT-01`) | Never hardcode literals or bypass semantic theme tokens and the `rem` spacing/type scale. |
| **Transparent HUD / telemetry overlays** (`WindowKind::Overlay`, e.g., `brunoulis/gpui_overlays`) | Deliberate-canvas geometry & `rust-gpui-guardrails` | Never force `gpui-kit` `Root`, form chrome, or `cx.theme()` dialog rules onto transparent custom canvases; use explicit pixel/geometry contracts and `paint_antialiased_rect` / `paint_antialiased_outline`. |
| **Custom or Flutter-hybrid theme layers** | Project token table + this skill's rules | Map the semantic roles and scale rules below onto the project's existing theme struct rather than forcing `gpui-kit` type names. |

## 2. Tokens Over Literals (`GPUI-DESIGN-01`)

### Semantic Color Tokens & GPUI `Hsla` Units

- **Never hardcode hex, `rgb(...)`, or `hsla(...)` color literals in desktop app views.** Read semantic roles from `cx.theme()` (or the project/fork's equivalent semantic token table) so light/dark and high-contrast themes remain consistent.
- **Remember GPUI `Hsla` hue is normalized `0.0..=1.0`, not degrees (`0..=360`).** Writing `hsla(210.0, ...)` silently produces the wrong hue or clamps; keep palette math inside theme definitions, never scattered inside `render()`.
- **Preserve semantic contrast:** never tint text with arbitrary alpha fades until contrast drops below readable desktop thresholds; use the theme's muted/secondary foreground tokens.

| Semantic Role (`cx.theme()` / Equivalent) | Intended Use |
| --- | --- |
| `background`, `foreground` | Primary canvas surface and default body text / icon ink. |
| `group_box`, `popover`, `sidebar` | Grouped card surfaces, floating menus/popovers, and persistent navigation rail surfaces. |
| `muted` | De-emphasized secondary backgrounds, subtle dividers, and muted captions. |
| `primary` | Single default Enter-committed action and active primary focus/selection accents. |
| `danger`, `warning`, `success`, `info` | High-signal status feedback and destructive actions only—never routine decoration. |

### `rem` Scaling Over Arbitrary `px(...)`

- **Never hardcode arbitrary `px(...)` spacing, control heights, or font sizes in desktop layouts.** Use `rem`-based scale helpers (`p_2()`, `gap_3()`, `text_sm()`, `h_8()`, `size_4()`, or the resolved library's `rem` equivalents) so theme font-size zoom scales padding, gaps, row heights, and icons proportionally.
- **Verify exact helper names per stack (`GPUI-API-01`):** `gpui` provides `rem(...)` / `px(...)` length constructors and `Styled` helpers (`p_2()`, `gap_3()`, `text_sm()`, `h_8()`, `size_4()`), while component crates may expose semantic size enums; inspect `Cargo.lock`/source before writing helpers.
- **Deliberate `px(...)` exceptions:** reserve raw `px(...)` strictly for intentional `1px` hairlines/dividers, explicit focus-ring strokes, or deliberate-canvas HUD/chart geometry inside `WindowKind::Overlay`.

```rust
// Desktop view: read theme tokens + rem scale (verify field/method names per GPUI-API-01)
let theme = cx.theme(); // or project/fork semantic token struct
// Good: theme.group_box, theme.foreground, p_3(), gap_2(), text_sm(), h_8()
// Bad:  rgb(0x1e1e2e), hsla(210.0, 0.5, 0.5, 1.0) (hue must be 0.0..=1.0), p(px(12.)), h(px(32.))
```

### Desktop Chrome vs Transparent HUD Canvas Boundary

- **Desktop chrome (`gpui-kit`, `gpui-component`, pure `gpui` windows):** govern every surface with semantic theme tokens, `rem` typography/spacing, `Tab`/`Escape` keyboard contracts, and `Root` modal layers (one `Root` per window when overlays are used).
- **Transparent HUD overlays (`WindowKind::Overlay`, e.g., `gpui_overlays`):** treat as deliberate canvases with explicit coordinate/geometry contracts; use `window.paint_antialiased_rect` / `window.paint_antialiased_outline` for fractional edges instead of forcing form chrome, `Root` dialogs, or `rem` flow assumptions onto fixed-footprint HUD widgets.

## 3. Desktop-First Ergonomics & Proportions (`GPUI-LAYOUT-01`)

Desktop windows run across large, resizable displays with pointer + keyboard input—never import mobile drawer or fixed-card assumptions:

- **Keyboard-first navigation:** every desktop workflow must operate cleanly via `Tab` / `Shift+Tab`, `.tab_stop(true)`, typed `Action` structs, and `secondary-` cross-platform shortcuts (`Cmd` on macOS, `Ctrl` on Windows/Linux). Never rely on hover-only reveals or unfocusable `div` click targets.
- **Persistent workspace chrome:** use persistent toolbars, status strips, and sidebars with explicit **min / preferred / max** width bounds rather than collapsing desktop tools into mobile drawers.
- **Content-driven master-detail splits:** size sidebar/navigation vs detail/editor panes proportionally to content (~1/3–2/3, or a bounded navigation rail + `.flex_1().min_w_0()` workspace pane) instead of arbitrary `50/50` splits that starve primary work surfaces.
- **Tabular numerals for comparable numbers:** enable tabular figures (or monospace numeric styling where the font/`TextSystem` setup supports it) on numeric table columns, timers, counters, and live telemetry readouts so changing digits never jitter column alignment.
- **Taffy flex & clipping discipline:**
  - Never omit `.min_w_0()` on truncating horizontal flex children or `.min_h_0()` on scrolling flex containers.
  - Never omit `.flex_shrink_0()` on leading/trailing icons, status dots, or badges beside variable-width text.
  - Always reserve outward focus-ring clearance inside `.overflow_hidden()` containers and match inner corner radii to clipped outer panels.

## 4. Control, Variant & Overlay Semantics

Never wrap library controls solely to rename methods or re-export existing builders without enforcing real domain invariants or reusable behavior.

| Control / Variant | Required Semantic Contract | Prohibited Misuse |
| --- | --- | --- |
| `Button` vs `Link` | `Button` executes internal app commands or state changes; `Link` navigates to external URLs or `mailto:` addresses. | Never use `Link` for mutating app actions or `Button` where external-link semantics and URL preview/open behavior belong. |
| `primary` variant | Reserved strictly for the **single default Enter commitment** action in a form, dialog, or wizard step. | Never apply `primary` to toolbar `"Add"` buttons, multi-button header rows, or lone frequent actions. |
| `danger` variant | Reserved strictly for **destructive or irreversible** actions (delete, reset, revoke), paired with confirmation when impactful. | Never use `danger` for visual emphasis, non-destructive warnings, or cancel/close controls. |
| `Badge` & `Alert` | Scarce semantic status indicators (`warning`, `danger`, `success`, `info`) surfacing actionable state. | Never badge every table row or promote routine helper copy into a banner `Alert`. |

Keep overlay controls distinct by keyboard, focus, and dismissal behavior—never swap them interchangeably:

| Overlay Control | Trigger & Purpose | Focus & Dismissal Contract |
| --- | --- | --- |
| `Menu` | Context or menu-bar command list | Arrow-key item navigation; closes on activation or `Escape`. |
| `Dropdown` | Button-triggered action or filter list | Anchored to trigger; restores focus to trigger on close. |
| `Popover` | Anchored rich non-modal content | Manages internal focus; dismisses on outside click or `Escape` without blocking background edits. |
| `Select` | Single/multi value picker | Reflects current value in trigger; supports arrow keys and typeahead matching. |
| `CommandPalette` | Global command or entity launcher | `secondary-` shortcut; opens with immediate search-input focus and fuzzy filtering. |

## 5. Spatial Rhythm, States & Copy Discipline

- **Inner-before-outer spacing:** design padding from control/card internals outward, then set parent container gaps; never stack full panel padding around already padded card groups (avoid double-padded nested gutters).
- **Typography & density rhythm:** maintain clear separation between section headers, primary row labels, and muted helper/metadata text via theme hierarchy and `rem` type steps (`text_xs()`, `text_sm()`, `text_base()`) rather than relying solely on color differences.
- **Single vertical alignment spine:** align stacked form labels, section headings, and list row titles along one vertical edge; reserve fixed `.flex_shrink_0()` lanes for optional leading icons or trailing badges so missing adornments never shift text horizontally.
- **Complete interactive states:** every interactive control must render distinct default, hover, active, keyboard focus-visible, and **disabled** states:
  - Disabled state must suppress hover/active visual feedback **and** block click, keyboard activation, and drag handlers.
  - Focus-visible rings must remain unclipped on all four sides (pad inside `.overflow_hidden()` or draw inward focus rings).
- **Complete data-view states:** every async, filtered, or collection view must define explicit **empty**, **loading**, and **error** states with actionable recovery (e.g., clear filter, retry) rather than blank panels.
- **Specific object + verb confirmation copy:** name the concrete target and action in dialogs and buttons—never ship generic `"Are you sure?"` prompts or vague `"OK"` / `"Yes"` buttons.
  - Confirmation title + action: `"Delete \"Roadmap\"?"` with `"Delete"` + `"Cancel"` (never `"Are you sure?"` + `"OK"`).
  - Empty & filter states: `"No matching presets"` with `"Clear filters"` (never an unexplained blank table).
  - Error recovery: `"Failed to load presets"` with `"Retry"` (never `"Error occurred"` alone).

## 6. Staged Debt Adoption & Honest Verification

Migrate legacy design debt **module-by-module**: when editing a screen with legacy literal hex/RGB colors or raw `px(...)` spacing, convert the touched module cleanly and track remaining legacy modules separately rather than mixing high-risk whole-repo visual rewrites into unrelated fixes.

### Pre-Handoff Design Audit Checklist

1. Zero raw hex/`rgb`/`hsla` literals or arbitrary `px(...)` spacing in touched desktop views (except deliberate `1px` dividers, focus strokes, or `WindowKind::Overlay` canvases).
2. `WindowKind::Overlay` HUDs remain deliberate canvases—no forced `Root`, dialog chrome, or form abstractions.
3. Master-detail panes use content-driven proportions (~1/3–2/3), `.min_w_0()`/`.min_h_0()`, and `.flex_shrink_0()` on adornments.
4. `primary`, `danger`, `Link`, and overlay controls (`Menu`/`Dropdown`/`Popover`/`Select`/`CommandPalette`) obey distinct keyboard/focus contracts.
5. Disabled controls block handlers, data views define empty/loading/error states, and confirmations use object+verb copy.

### Verification Tiers

Report verification honestly using these tiers—**never claim default `cargo check` or `cargo clippy` enforces visual tokens, `rem` scaling, or copy quality**:

| Check | Tier | What It Actually Proves |
| --- | --- | --- |
| Semantic tokens (`cx.theme()` / fork table), `Hsla` `0.0..=1.0`, `rem` scale, no single-purpose control wrappers | `Review` (+ optional project regex/AST lint) | Manual source review (and repo-configured pattern lints, if any); default Rust compiler and Clippy lints do not check design tokens or `rem` usage. |
| Control variants (`primary`/`danger`/`Link`), `Menu`/`Dropdown`/`Popover`/`Select`/`CommandPalette` boundaries, object+verb copy | `Review` | Source and copy audit; verify `WindowKind::Overlay` HUD canvases were not forced into `Root`/form chrome. |
| Disabled handler blocking, `Tab` / `Shift+Tab` / `Escape`, focus restoration | `Test` + `Review` | Targeted `#[gpui::test]` / `#[gpui_kit::test]` assertions verify interactive suppression and focus contracts. |
| Light/dark contrast, font-size zoom (`rem` scaling), master-detail proportions, tabular numerals, truncation | `Review` (visual inspection) | Rendered screenshots or live inspection at min/max window sizes and elevated theme font sizes; headless tests alone never prove visual layout or contrast. |
