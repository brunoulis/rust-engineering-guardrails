# Rust GPUI, GPUI Kit & Embedded Overlays Multi-Skill Suite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Evolve `rust-engineering-guardrails` into a 3-skill suite (`rust-engineering-guardrails` core + `skills/rust-gpui-guardrails/` + `skills/rust-gpui-design-system/`) that works seamlessly across upstream `gpui`, `gpui-kit`, `gpui-component`, `gpui-fast`, and `brunoulis/gpui_overlays` (`paceforge/main`) embedded in a Flutter host, backed by multi-skill installers, automated repository verification, and CI smoke tests.

**Architecture:** Mirror `flutter-engineering-guardrails`'s proven suite layout: keep the core skill and auditor (`rust-guardrails` v1.5.0) at repo root, place self-contained companion skills under `skills/<name>/` with 1-level internal `references/` (zero relative links escaping `skills/<name>/`), upgrade `install.sh`/`install.ps1` to install all 3 skills by default with `--core-only`/`--skill`/`--list-skills`, and enforce frontmatter, self-containment, version parity (`1.7.0`), and installer roster parity in `.github/scripts/verify-repo.py` and `.github/workflows/skill-ci.yml`.

**Tech Stack:** Markdown (Agent Skills frontmatter standard), POSIX `sh` (`install.sh`), Windows PowerShell 5.1 / `pwsh` (`install.ps1`), Python 3 stdlib (`.github/scripts/verify-repo.py`), Rust 1.96 (`tools/rust-guardrails/src/report.rs` version string sync), GitHub Actions YAML.

**Spec:** `docs/superpowers/specs/2026-12-27-rust-gpui-skill-suite-design.md`

## Global Constraints

- Skill version across root `SKILL.md`, `skills/*/SKILL.md`, `README.md`, `AGENTS.md`, and `tools/rust-guardrails/src/report.rs` MUST be `1.7.0`; auditor package version MUST stay `1.5.0`; MSRV MUST stay `1.96`; `contracts/guardrails-report.schema.json` SHA-256 MUST stay unchanged.
- Every `SKILL.md` (root and companions) MUST use only Agent Skills `SPEC_FRONTMATTER` keys (`name`, `description`, `license`, `compatibility`, `metadata`, `allowed-tools`), `license: MIT`, `metadata.family: engineering-guardrails`, `description` length 1..=1024 without unquoted `: ` or ` #`.
- Companion skills under `skills/<name>/` MUST be strictly self-contained: zero relative Markdown links escaping `skills/<name>/`; `rust-gpui-guardrails` uses strictly 1-level routing (`SKILL.md` → `references/*.md`, each <= ~2.6k tokens).
- Rules MUST use verifiable negative polarity ("Never…"), declare honest verification tiers (`Enforced` / `Test` / `Review`), and remain non-blocking across pure `gpui`, `gpui-kit`, `gpui` + `gpui-component`/`gpui-base`, `gpui-fast`, and `brunoulis/gpui_overlays` (`paceforge/main` commit `6c6c734`).
- `install.ps1` MUST remain valid under Windows PowerShell 5.1 syntax rules (no `1>&2`, no PowerShell 7-only operators); Windows CI steps MUST execute one command per step (`docs/pitfalls.md`).
- Core skill payload installation MUST exclude `skills/` so companion skills are never nested inside `.agents/skills/rust-engineering-guardrails/`.

## Review Focus

1. **Nested `skills/` leak or missing `references/` in installed payloads:** installing the 3-skill suite could accidentally copy `skills/` inside core or drop `skills/rust-gpui-guardrails/references/` when installing the companion skill — pinned in Task 3 & Task 6 smoke tests asserting `! -d <core>/skills` and `-f <gpui>/references/embedded-flutter-and-overlays.md`.
2. **Invalid flag combinations and scoped `--with-tool` / `--clean-cache` in installers:** passing `--core-only --skill rust-gpui-guardrails`, an unknown `--skill foo`, or `--skill rust-gpui-guardrails --with-tool` / `--clean-cache` (without core selected) must fail fast with exit `64` on invalid flags and safely skip core-only tool build/cache steps when core is unselected — pinned in Task 3 smoke tests.
3. **Validator blind spot on `install.ps1` roster drift or unquoted/quoted YAML versions:** a copy-paste bug comparing `sh_set` instead of `ps_set`, or regex failing on unquoted `1.7.0` vs quoted `"1.7.0"` in `metadata.version`, would let `install.ps1` drift silently — pinned in Task 4 negative verification checks.
4. **Accidental stack lock-in or unverified fork API drift in companion skills:** wording that forbids `gpui` alongside `gpui-component` or forces `gpui-kit` `Root` onto bare `WindowKind::Overlay` HUDs would break either upstream `gpui` or `brunoulis/gpui_overlays` — pinned in Task 1 & Task 2 explicit dual-stack contract checks (upstream + `paceforge/main`).
5. **Auditor report regression after bumping `skillVersion` in `report.rs`:** changing `"1.6.0"` → `"1.7.0"` must keep both default AST and `--no-default-features` core tests, Clippy, and `guardrails` JSON schema export passing — pinned in Task 5 Rust build/test/schema checks.

---

### Task 1: Author `skills/rust-gpui-guardrails/` (Entry Point + 5 Internal References)

**Files:**
- Create: `skills/rust-gpui-guardrails/SKILL.md`
- Create: `skills/rust-gpui-guardrails/references/architecture-and-state.md`
- Create: `skills/rust-gpui-guardrails/references/async-and-performance.md`
- Create: `skills/rust-gpui-guardrails/references/layout-focus-and-a11y.md`
- Create: `skills/rust-gpui-guardrails/references/embedded-flutter-and-overlays.md`
- Create: `skills/rust-gpui-guardrails/references/testing-and-refactoring.md`

**Interfaces:**
- Consumes: Spec contracts (`GPUI-API-01` through `GPUI-TEST-01`, `GPUI-EMBED-01`, `GPUI-OVERLAY-01`, verified `brunoulis/gpui_overlays` `paceforge/main` `6c6c734` signatures).
- Produces: Self-contained skill directory `skills/rust-gpui-guardrails/` with `name: rust-gpui-guardrails`, `license: MIT`, `metadata.version: "1.7.0"`, `metadata.family: engineering-guardrails`, and 5 internal 1-level references linked strictly via `references/<file>.md`.

- [ ] **Step 1: Write `skills/rust-gpui-guardrails/SKILL.md`**

Create `skills/rust-gpui-guardrails/SKILL.md` (~90–115 lines) containing:
- Valid `SPEC_FRONTMATTER` YAML (`name: rust-gpui-guardrails`, folded `description: >-` covering `gpui`, `gpui-kit`, `gpui-component`, `gpui-base`, `gpui-fast`, and embedded/overlay forks like `gpui_overlays` on Flutter hosts, `license: MIT`, `compatibility`, `metadata: { version: "1.7.0", family: "engineering-guardrails" }`).
- **Step 0 — Manifest-first stack check:** inspect `Cargo.toml`, `Cargo.lock`, and `[patch]` first; support pure `gpui`, `gpui-kit`, `gpui` + `gpui-component`/`gpui-base`, `gpui-fast`, and `brunoulis/gpui_overlays` (`paceforge/main`) without blocking or forcing migrations.
- **Non-Negotiable P0 Prohibitions** (`GPUI-API-01`, `GPUI-DEP-01`, `GPUI-STATE-01`, `GPUI-STATE-02`, `GPUI-ERR-01`, `GPUI-LIFE-01`, `GPUI-EMBED-01`) formulated in negative polarity with honest verification tiers (`Enforced` / `Test` / `Review`).
- **1-Level Reference Routing Table** mapping each task area directly to one of the 5 `references/*.md` files.
- **Mandatory Verification Gates** (`cargo check`, `cargo clippy -D warnings`, `#[gpui::test]` / `#[gpui_kit::test]` with `run_until_parked()` / manual frame delivery, and explicit native visual/screen-reader/Windows QA caveat).

- [ ] **Step 2: Write `skills/rust-gpui-guardrails/references/architecture-and-state.md`**

Create `references/architecture-and-state.md` (<= ~2.6k tokens) covering:
- Stack & fork detection matrix (pure `gpui` + `gpui_platform`, `gpui-kit` single-crate re-exports and `gpui` `main` divergence note, standalone `gpui-component`/`gpui-base`, `gpui-fast` with `default-features = false`, and git/path/`[patch]` forks like `brunoulis/gpui_overlays` with rationale/tracking comments).
- `GPUI-DEP-01` (prevent accidental duplicate `gpui` versions via `cargo tree -d`, prevent unintentional `gpui-pre` feature unification, prohibit unapproved copying of GPL-3.0 `zed/ui` & `zed/theme` source).
- `GPUI-ARCH-01`: downward layer dependencies (`gpui-base` never imports `gpui-component` theme/colors), deterministic init order (`rust_i18n::extend!` → `gpui_kit::init(cx)` → `add_fonts` → theme → `Root`), one `Root` per GPUI window/surface when using component overlays (never forced onto bare `WindowKind::Overlay` HUDs), no child entity creation in `render()`, no `Vec<Entity<Row>>` data catalogs.
- Primitive selection (`RenderOnce` vs `Entity<T>` vs `canvas()` vs manual `Element`), `window.use_keyed_state` viewport-only scope (`GPUI-ID-01`), `SharedString` vs `String` vs `&str`, constructor + builder API (no `pub` fields on reusable components), exhaustive enum matching & reuse-key completeness.

- [ ] **Step 3: Write `skills/rust-gpui-guardrails/references/async-and-performance.md`**

Create `references/async-and-performance.md` (<= ~2.6k tokens) covering:
- Single-thread foreground invariant (`&App`, `&mut App`, `window: &mut Window` before `cx`, `this` in closures, `cx` reserved for GPUI).
- `GPUI-STATE-01` double-lease prevention (operate on `this`, use shadowed inner `cx`, defer focus/tree mutations with `cx.defer` / `cx.defer_in`) and `GPUI-ERR-01` zero-panic rule (`cx.try_global::<T>()`, `if let Ok(path) = path.build()`, atlas/texture `Option` misses, `WeakEntity`/`AsyncWindowContext` `Result`).
- `GPUI-STATE-02` `render()` & `prepaint()` purity; `GPUI-LIFE-01` `Subscription` and `Task<T>` ownership (`_subscriptions`, `Option<Task<()>>`, deliberate `.detach()`/`.detach_and_log_err(cx)`).
- `GPUI-ASYNC-01` (`cx.spawn` = UI thread, `cx.background_spawn` = CPU compute, `gpui_tokio` for Tokio I/O without starving shared background threads, no raw `std::thread`, `WeakEntity<T>` in long tasks, monotonic `operation_id` + mutually exclusive state machine).
- `GPUI-ASYNC-02` (bounded channels, drain with `try_recv()` after `recv_async().await` + single `cx.notify()` per batch, `PartialEq` formatted-model comparison before notifying overlays, bounded `VecDeque` history buffers).
- `GPUI-LIST-01` (`uniform_list` + `UniformListScrollHandle`, `list` + retained `ListState` with incremental height updates, model-level search) + `gpui-fast` caveats (untracked state needs explicit `cx.notify()`/`cx.refresh_windows()`, `LIST_LAYERS` disabled, up to 64 MB tile budget per window) + evidence-based perf reporting (no unmeasured claims; distinguish headless CPU from GPU/compositor presentation).

- [ ] **Step 4: Write `skills/rust-gpui-guardrails/references/layout-focus-and-a11y.md`**

Create `references/layout-focus-and-a11y.md` (<= ~2.6k tokens) covering:
- `GPUI-LAYOUT-01` Taffy flexbox/grid & GPUI painting traps table (`.min_w_0()`/`.min_h_0()`, `.flex_shrink_0()`, bounded scroll ancestors + sibling headers, rounded parents do not clip children, `overflow_hidden()` clipping outward focus rings, `canvas` bounds do not auto-clip).
- `TextSystem` (no char-count width estimates, no `width()` as ink bounds or `font_size` as line height, shared metrics across measure/caret/hit-test/paint) and `ImageCache` (LRU) + `RenderImage`.
- `GPUI-FOCUS-01` (`FocusHandle` created in `Entity` not `render()`, `.tab_stop(true)`, `.track_focus(&self.focus_handle)` on `key_context` element, `contains_focused(window, cx)`, typed `Action` + `secondary-` cross-platform modifier, disabled controls block handlers).
- 5-step modal/overlay protocol (`WindowExt` or `deferred()` + `anchored()` + `.occlude()` + `.on_mouse_down_out(...)`; save focus → focus first enabled control → trap Tab/Shift+Tab → Escape closes top layer → restore saved or stable fallback).
- AccessKit (`accessibility_id`/`accessibility_label`, native screen-reader verification), `GPUI-I18N-01` (`rust-i18n` deep-merge, custom keys outside `gpui_component`, `set_locale` + `cx.notify()`/`cx.refresh_windows()`, no fragment concatenation, `add_fonts` before first window, RTL leading/trailing axes), and macOS/Windows/Linux X11/Wayland platform caveats (`WebView` needs X11/XWayland, Linux `NativeMenu` falls back to `Root`-hosted `PopupMenu`).

- [ ] **Step 5: Write `skills/rust-gpui-guardrails/references/embedded-flutter-and-overlays.md`**

Create `references/embedded-flutter-and-overlays.md` (<= ~2.6k tokens) grounded in verified `brunoulis/gpui_overlays` (`paceforge/main`, commit `6c6c734`, patches P0–P14) + general embedded Flutter-host integration:
- When to load: embedded GPUI inside Flutter (or another foreign host) and always-on-top transparent overlays via `brunoulis/gpui_overlays` (`paceforge/main`).
- `GPUI-EMBED-01` panic boundary & permanent poisoning with verified signatures (`gpui::platform_panic_boundary`, `gpui::platform_poisoned`, `gpui::set_platform_panic_hook`, `ApplicationHandle::update`, macOS `dispatch2` `extern "C"` abort risk, no GPUI calls inside panic hook, no `panic = "abort"`, irreversible process-wide poisoning).
- Embedded lifecycle & task liveness: close all GPUI windows before dropping `ApplicationHandle`; use `.fallible()` for any `Task` that may outlive `App` (avoid `"Task polled after completion"` panic); Windows `Drop` runs on host thread without panic boundary.
- Foreign host process hygiene: never call `set_app_identity` (mutates process-wide `AppUserModelID`), `timeBeginPeriod(1)` is process-wide, host `.exe` manifest must declare Common Controls v6 + `PerMonitorV2` when `windows-manifest` is off; explicit focus/IME arbitration and external Flutter→GPUI state invalidation (`cx.notify()`/`cx.refresh_windows()`).
- `GPUI-OVERLAY-01` verified `WindowKind::Overlay` contract: `OverlayOptions { taskbar: TaskbarPresence::..., presentation: OverlayPresentation::... }` + `WindowBackgroundAppearance::Transparent` (macOS + Windows only; rejected on Linux/web/iOS); click-through modes via `window.set_input_region(Some(&[]))` / `Some(&[bounds])` / `None`; move/resize (`start_window_move`/`start_window_resize`) in `on_mouse_down` (not `on_mouse_move`); `OverlayPresentation::Immediate` + `window.request_early_frame()` paired for push-driven overlays (not with `request_animation_frame()`); `PartialEq` diff before `cx.notify()`; P12 Metal shared `DeviceState` (512 command buffers, 2 drawables/overlay, per-window glyph atlas); P13 `window.paint_antialiased_rect` / `paint_antialiased_outline` for fractional edges.
- Dual-side verification contract (coordinate with `flutter-rust-and-ffi` when installed; report Rust/GPUI and Flutter host results separately).

- [ ] **Step 6: Write `skills/rust-gpui-guardrails/references/testing-and-refactoring.md`**

Create `references/testing-and-refactoring.md` (<= ~2.6k tokens) covering:
- `GPUI-TEST-01`: `test-support` strictly in `[dev-dependencies]`; `#[gpui::test]` / `#[gpui_kit::test]` with `TestAppContext`, `VisualTestContext`, `cx.background_executor().timer()`, `cx.advance_clock()`, `run_until_parked()`—zero `std::thread::sleep` to wait/order work.
- GPUI `main` / `paceforge/main` manual frame delivery (`run_frame`, `run_until_parked_with_frame`) and `TestAppContext::set_asset_source` (P8).
- Deterministic debugging workflow: `SEED=<n>`, `ITERATIONS=<n>`, `PENDING_TRACES=1`, `DEBUG_SCHEDULER=1`, `GPUI_HEADLESS=1`, and leak checking (`leak-detection` feature or `GPUI_LEAK_DETECTION=1`, `LEAK_BACKTRACE=1`, `WeakEntity::assert_released`).
- 5 mandatory regression scenarios (unrelated redraw mid-interaction, view close with inflight task, cancellation & rapid session switch with `operation_id`, full overlay focus cycle, offscreen/native visual & screen-reader verification).
- Cross-target build & QA caveats (`--features gpui_platform/runtime_shaders` on macOS without Metal Toolchain; `llvm-rc` in `PATH` or `--no-default-features` / `cargo xwin` for Windows cross-check from macOS; `crates/gpui_visual_tests/fonts/fetch-cjk-font.sh` per worktree; cross-compilation never replaces Windows HLSL/DirectComposition/click-through QA).
- 4-phase incremental audit & refactoring playbook (Phase 0 baseline + characterization test → Phase 1 P0 panics/lifecycles/embedded boundary → Phase 2 architecture/virtualization/batching/`PartialEq` → Phase 3 design tokens/focus/a11y as staged debt).

- [ ] **Step 7: Verify Task 1 structure, budgets, and zero escaping links**

Run: `wc -l skills/rust-gpui-guardrails/SKILL.md skills/rust-gpui-guardrails/references/*.md && grep -rn "\.\./" skills/rust-gpui-guardrails/ || true`
Expected: `SKILL.md` ~90–120 lines, each reference file concise (<= ~200 lines / ~2.6k tokens), zero `../` escaping links.

---

### Task 2: Author `skills/rust-gpui-design-system/SKILL.md`

**Files:**
- Create: `skills/rust-gpui-design-system/SKILL.md`

**Interfaces:**
- Consumes: Spec design-system contract (`GPUI-DESIGN-01`, `GPUI-LAYOUT-01` desktop ergonomics, deliberate-canvas boundary for transparent `WindowKind::Overlay` HUDs).
- Produces: Self-contained skill `skills/rust-gpui-design-system/SKILL.md` with `name: rust-gpui-design-system`, `license: MIT`, `metadata.version: "1.7.0"`, `metadata.family: engineering-guardrails`, zero relative links escaping its folder.

- [ ] **Step 1: Write `skills/rust-gpui-design-system/SKILL.md`**

Create `skills/rust-gpui-design-system/SKILL.md` (~130–165 lines) covering:
- Valid `SPEC_FRONTMATTER` YAML (`name: rust-gpui-design-system`, `description: >-` without unquoted `: ` or ` #`, `license: MIT`, `compatibility`, `metadata: { version: "1.7.0", family: "engineering-guardrails" }`).
- **Scope & stack adaptation:** applies to desktop application screens/components in `gpui-kit`, `gpui-component`, pure `gpui`, or custom/Flutter-hybrid themes. Explicitly distinguishes **desktop app chrome** (governed here) from **transparent HUD / telemetry overlays (`WindowKind::Overlay`)**, which follow deliberate-canvas geometry rather than form chrome or `Root` dialogs.
- **Tokens over literals (`GPUI-DESIGN-01`):** never use hardcoded hex/rgb/hsla literals (note GPUI `Hsla` hue is `0.0..=1.0`, not degrees); read semantic roles from `cx.theme()` (`background`, `foreground`, `group_box`, `popover`, `sidebar`, `muted`, `primary`, `danger`, `warning`, `success`, `info`) or the project/fork's equivalent semantic token table. Use `rem`-based helpers (`p_2()`, `gap_3()`, `text_sm()`, `h_8()`, `size_4()`) over raw `px(...)` so theme font-size zoom scales the UI consistently.
- **Desktop-first ergonomics & control semantics:** keyboard-first navigation, persistent toolbars/sidebars (min/preferred/max width; ~1/3–2/3 content-driven master-detail instead of arbitrary 50/50), tabular numerals for comparable numeric columns; `Button` for internal commands vs `Link` strictly for external URLs/email; `primary` strictly for default Enter commitment (never toolbar "Add" or lone frequent buttons); `danger` strictly for destructive actions; scarce semantic `Badge`/`Alert`; distinct keyboard/focus contracts across `Menu`, `Dropdown`, `Popover`, `Select`, and `CommandPalette`; never wrap library controls solely to rename methods.
- **Spatial rhythm, states, and copy:** inner-before-outer spacing (avoid double padding on cards inside padded panels), single vertical alignment spine with reserved icon/badge lanes, complete visual states (disabled suppresses hover/active and blocks handlers; empty/loading/error states), and object+verb confirmation copy (e.g., `"Delete \"Roadmap\"?"` with `"Delete"`, never `"Are you sure?"` with `"OK"`).
- **Staged debt adoption:** migrate legacy literal colors/pixels module-by-module rather than forcing massive risky diffs.

- [ ] **Step 2: Verify Task 2 structure and self-containment**

Run: `wc -l skills/rust-gpui-design-system/SKILL.md && grep -rn "\.\./" skills/rust-gpui-design-system/ || true`
Expected: ~130–165 lines, zero `../` links.

---

### Task 3: Upgrade `install.sh` and `install.ps1` to the 3-Skill Suite Installer

**Files:**
- Modify: `install.sh`
- Modify: `install.ps1`

**Interfaces:**
- Consumes: `skills/rust-gpui-guardrails/` (Task 1) and `skills/rust-gpui-design-system/` (Task 2).
- Produces:
  - `install.sh` declaring `CORE_SKILL="rust-engineering-guardrails"`, `COMPANION_SKILLS="rust-gpui-guardrails rust-gpui-design-system"`, `ALL_SKILLS="$CORE_SKILL $COMPANION_SKILLS"`, supporting `--core-only`, `--skill <csv>`, `--list-skills`, `RUST_RAILS_CORE_ONLY`, `RUST_RAILS_SKILLS`.
  - `install.ps1` declaring `$CoreSkill = 'rust-engineering-guardrails'`, `$CompanionSkills = @('rust-gpui-guardrails', 'rust-gpui-design-system')`, `$AllSkills = @($CoreSkill) + $CompanionSkills`, supporting `-CoreOnly`, `-Skill <csv>`, `-ListSkills`, `RUST_RAILS_CORE_ONLY`, `RUST_RAILS_SKILLS`.

- [ ] **Step 1: Update `install.sh` for 3-skill suite install, selection, and uninstall**

Modify `install.sh` mirroring `flutter-engineering-guardrails/install.sh` while preserving all Rust-specific features (`--jobs`, `--clean-cache`, `--with-tool` binary promotion + `target/` cleanup, RAM/disk guards):
- Replace `SKILL_NAME` with `CORE_SKILL`, `COMPANION_SKILLS`, `ALL_SKILLS`.
- Add `agent_target_dir "$agent" "$scope" "$project_dir" "$sname"` (4th argument for skill name).
- Add CLI flags `--core-only`, `--skill <list>` / `--skill=<list>`, `--list-skills`, env vars `RUST_RAILS_CORE_ONLY` and `RUST_RAILS_SKILLS`. Reject `--core-only` combined with `--skill` (exit `64`) and unknown skill names (exit `64`).
- Keep `copy_runtime_payload` for `CORE_SKILL` (explicitly whitelisting root runtime dirs so `skills/` is never nested inside core) and add `copy_companion_payload "$staging_src/skills/$sname" "$payload_dir" "$sname"` (copies all files & subdirectories like `references/` plus repo `LICENSE` and `.install-manifest`).
- Loop install, symlink/`--copy`, `--dry-run`, safety unmanaged-dir check, and `--uninstall` across all `$selected_skills`.
- Scope `--clean-cache` and `--with-tool` strictly to when `$CORE_SKILL` is in `$selected_skills` (if `--clean-cache` is run with `--skill` excluding core, print a clear skip message instead of failing).

- [ ] **Step 2: Update `install.ps1` with identical 3-skill suite behavior (PowerShell 5.1 safe)**

Modify `install.ps1` with exact feature parity to `install.sh`:
- Add `[switch]$CoreOnly`, `[string[]]$Skill = @()`, `[switch]$ListSkills` parameters and `RUST_RAILS_CORE_ONLY`, `RUST_RAILS_SKILLS` env var support.
- Declare `$CoreSkill`, `$CompanionSkills`, `$AllSkills`, `Get-AgentTargetDir -AgentName ... -ScopeName ... -ProjDir ... -SkillDirName ...`.
- Reject `-CoreOnly` combined with `-Skill` and unknown skill names with clear error messages.
- Copy core payload (without `skills/`) for `$CoreSkill` and copy `skills\<sname>\*` + `LICENSE` + `.install-manifest` for each companion skill.
- Loop dry-run, safety check, install/junction/`-Copy`, and `-Uninstall` over `$selectedSkills`; scope `-CleanCache` and `-WithTool` to when `$CoreSkill` is selected.
- Keep strict PowerShell 5.1 syntax compatibility (no `1>&2`, no ternary `? :`, no `??`).

- [ ] **Step 3: Syntax-check and smoke-test `install.sh` (including Review Focus #1 and #2)**

Run:
```sh
sh -n install.sh &&
./install.sh --list-skills &&
tmp_proj=$(mktemp -d "${TMPDIR:-/tmp}/rust-suite-test.XXXXXX") &&
trap 'rm -rf "$tmp_proj"' EXIT &&
./install.sh --source . --project "$tmp_proj" --all &&
test -f "$tmp_proj/.agents/skills/rust-engineering-guardrails/SKILL.md" &&
test ! -d "$tmp_proj/.agents/skills/rust-engineering-guardrails/skills" &&
test -f "$tmp_proj/.agents/skills/rust-gpui-guardrails/SKILL.md" &&
test -f "$tmp_proj/.agents/skills/rust-gpui-guardrails/references/embedded-flutter-and-overlays.md" &&
test -f "$tmp_proj/.agents/skills/rust-gpui-design-system/SKILL.md" &&
test -L "$tmp_proj/.claude/skills/rust-gpui-guardrails" &&
test -L "$tmp_proj/.claude/skills/rust-gpui-design-system" &&
./install.sh --project "$tmp_proj" --uninstall &&
test ! -e "$tmp_proj/.agents/skills/rust-engineering-guardrails" &&
test ! -e "$tmp_proj/.agents/skills/rust-gpui-guardrails" &&
test ! -e "$tmp_proj/.agents/skills/rust-gpui-design-system" &&
./install.sh --source . --project "$tmp_proj" --core-only &&
test -f "$tmp_proj/.agents/skills/rust-engineering-guardrails/SKILL.md" &&
test ! -e "$tmp_proj/.agents/skills/rust-gpui-guardrails" &&
./install.sh --project "$tmp_proj" --core-only --uninstall &&
./install.sh --source . --project "$tmp_proj" --skill rust-gpui-guardrails --with-tool &&
test -f "$tmp_proj/.agents/skills/rust-gpui-guardrails/SKILL.md" &&
test ! -e "$tmp_proj/.agents/skills/rust-engineering-guardrails" &&
./install.sh --project "$tmp_proj" --skill rust-gpui-guardrails --uninstall &&
(! ./install.sh --core-only --skill rust-gpui-guardrails 2>/dev/null) &&
(! ./install.sh --skill nonexistent-skill 2>/dev/null)
```
Expected: exit `0` for all assertions (both invalid flag invocations return non-zero exit `64`).

---

### Task 4: Extend `.github/scripts/verify-repo.py` for Companion Skills & Uniform Frontmatter

**Files:**
- Modify: `.github/scripts/verify-repo.py`

**Interfaces:**
- Consumes: `SKILL.md`, `skills/*/SKILL.md`, `install.sh` (`COMPANION_SKILLS="..."`), `install.ps1` (`$CompanionSkills = @(...)`), `README.md`, `tools/rust-guardrails/Cargo.toml`, `tools/rust-guardrails/src/report.rs`.
- Produces: Extended `verify-repo.py` with `parse_frontmatter()`, upgraded `check_frontmatter()`, and `check_companion_skills()` validating frontmatter, self-containment, version parity (both quoted and unquoted `metadata.version`), and installer roster parity for both `install.sh` and `install.ps1`.

- [ ] **Step 1: Add `parse_frontmatter()` and `check_companion_skills()` to `.github/scripts/verify-repo.py`**

Update `.github/scripts/verify-repo.py`:
- Update `check_versions()` regex for `SKILL.md` version to accept both quoted and unquoted (`r'^  version:\s*"?([0-9]+\.[0-9]+\.[0-9]+)"?'`).
- Add `parse_frontmatter(md_path: Path) -> dict[str, Any]` supporting folded `>-`/`|` descriptions and nested `metadata:` keys (preserving `metadata.hermes` without choking).
- Update `check_frontmatter()` on root `SKILL.md` to enforce `SPEC_FRONTMATTER` keys, `name == "rust-engineering-guardrails"`, `description` length 1..=1024 with no unquoted `: ` or ` #`, `license == "MIT"`, and `metadata.family == "engineering-guardrails"`.
- Add `check_companion_skills() -> tuple[int, list[str]]` validating for every `skills/<dir>/`:
  - `SKILL.md` exists, folder matches `^[a-z0-9-]+$`, `SPEC_FRONTMATTER` keys only, `name == folder`, `description` length 1..=1024 without unquoted `: ` or ` #`, `license == "MIT"`, `metadata.version == root`, `metadata.family == "engineering-guardrails"`.
  - Zero non-portable relative links escaping `skills/<dir>/` across `entry.rglob("*.md")` (outside fenced code blocks).
  - Exact set equality between `skills/` dirs, `COMPANION_SKILLS="..."` in `install.sh`, and `$CompanionSkills = @(...)` in `install.ps1` (using `discovered_set - ps_set` cleanly — fixing Review Focus #3).
- Wire `check_companion_skills()` into `main()` and include `{companion_count} companion skill(s) verified` in the `OK:` line.

- [ ] **Step 2: Run `verify-repo.py` BEFORE updating root `SKILL.md` version/frontmatter to confirm it catches mismatches**

Run: `python3 .github/scripts/verify-repo.py`
Expected: FAIL reporting root `SKILL.md` missing `license`/`metadata.family` and version mismatch `1.7.0 != 1.6.0` (proving the new checks actually fire!).

---

### Task 5: Update Core Docs, Cross-References, and Version Parity (`1.6.0` → `1.7.0`)

**Files:**
- Modify: `SKILL.md`
- Modify: `references/native-layout.md`
- Modify: `README.md`
- Modify: `INSTALL.md`
- Modify: `AGENTS.md`
- Modify: `tools/rust-guardrails/src/report.rs`

**Interfaces:**
- Consumes: Task 1–4 deliverables (`skills/rust-gpui-guardrails`, `skills/rust-gpui-design-system`, updated installers, updated `verify-repo.py`).
- Produces: Synchronized `1.7.0` skill suite across all root docs and auditor `report.rs` (`skillVersion`).

- [ ] **Step 1: Update root `SKILL.md` and `references/native-layout.md`**

- In `SKILL.md`: add `license: MIT`, `metadata.family: engineering-guardrails`, bump `version: 1.7.0` (keep `metadata.hermes.tags` and `SPEC_FRONTMATTER` compliance), and add a concise `## Companion skills` section at the bottom listing `rust-gpui-guardrails` and `rust-gpui-design-system`.
- In `references/native-layout.md`: add one concise sentence pointing to the companion skills `rust-gpui-guardrails` and `rust-gpui-design-system` when native UI uses GPUI, GPUI Kit, `gpui-component`, or embedded overlay forks such as `gpui_overlays`.

- [ ] **Step 2: Update `README.md`, `INSTALL.md`, and `AGENTS.md`**

- `README.md`: update badge `skill-v1.7.0`, document the 3-skill suite (`rust-engineering-guardrails` + `rust-gpui-guardrails` + `rust-gpui-design-system`), mention `--core-only`, `--skill`, `--list-skills` under Quick Start, and add `skills/` to the Repository Map table.
- `INSTALL.md`: document the 3-skill default install and add `--core-only` / `-CoreOnly`, `--skill` / `-Skill`, `--list-skills` / `-ListSkills` to the installer options table and examples.
- `AGENTS.md`: update skill version note (`currently 1.7.0 and 1.5.0`) and add a row in the component responsibility table for `Companion skills` (`skills/*/` → `install.sh`, `install.ps1`, `.github/scripts/verify-repo.py`, `SKILL.md`, `README.md`, `INSTALL.md`).

- [ ] **Step 3: Bump `"skillVersion"` in `tools/rust-guardrails/src/report.rs`**

Change `("skillVersion", "1.6.0".into()),` at line 366 to `("skillVersion", "1.7.0".into()),`. Leave `Cargo.toml` version at `1.5.0` and `Cargo.lock` untouched.

- [ ] **Step 4: Run `verify-repo.py` and full Rust auditor test/clippy/fmt + JSON schema export checks (Review Focus #5)**

Run:
```sh
python3 .github/scripts/verify-repo.py &&
cargo fmt --manifest-path tools/rust-guardrails/Cargo.toml --all -- --check &&
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked &&
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked --no-default-features &&
cargo clippy --manifest-path tools/rust-guardrails/Cargo.toml --locked --all-targets -- -D warnings &&
cargo clippy --manifest-path tools/rust-guardrails/Cargo.toml --locked --no-default-features --all-targets -- -D warnings
```
Expected: `verify-repo.py` reports `OK: ... 2 companion skill(s) verified, versions and frontmatter consistent.`, all Rust tests/clippy/fmt PASS.

---

### Task 6: Expand CI Suite Smoke Tests & Run End-to-End Verification

**Files:**
- Modify: `.github/workflows/skill-ci.yml`

**Interfaces:**
- Consumes: Task 3 installers (`install.sh`, `install.ps1`), Task 4 validator (`verify-repo.py`), Task 5 synced repo.
- Produces: CI coverage of the 3-skill suite install/uninstall/`--list-skills`/`--core-only`/`--skill` on both POSIX and Windows runners.

- [ ] **Step 1: Update `.github/workflows/skill-ci.yml` POSIX and Windows installer smoke tests**

- In POSIX `Smoke test POSIX installer, wrapper, and cache cleanup`:
  - Verify `./install.sh --list-skills`.
  - Verify `./install.sh --source . --project "$tmp_proj" --all --with-tool` installs all 3 canonical dirs + `.claude/skills/*` symlinks, promotes `bin/rust-guardrails`, cleans `target/`, does **not** create `<core>/skills/`, and includes `rust-gpui-guardrails/references/embedded-flutter-and-overlays.md`.
  - Verify `./install.sh --project "$tmp_proj" --uninstall` removes all 3 canonical dirs and symlinks.
  - Verify `./install.sh --source . --project "$tmp_proj" --core-only` installs only core, then uninstall.
  - Verify `./install.sh --source . --project "$tmp_proj" --skill rust-gpui-guardrails` installs only `rust-gpui-guardrails`, then uninstall.
- In Windows jobs (strictly **one command per step** per `docs/pitfalls.md`):
  - Keep PowerShell 5.1 syntax check on `install.ps1`, `scripts\run-guardrails.ps1`, `scripts\clean-cache.ps1`.
  - Add `-ListSkills` check, verify all 3 canonical dirs + no nested `skills\` after `-All -WithTool`, verify `-Uninstall` removes all 3, and add `-CoreOnly` and `-Skill rust-gpui-guardrails` smoke steps + cleanup.

- [ ] **Step 2: Run full local verification suite**

Run:
```sh
tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/rust-schema-verify.XXXXXX") &&
trap 'rm -rf "$tmp_dir"' EXIT &&
mkdir -p "$tmp_dir/empty" &&
cargo run --manifest-path tools/rust-guardrails/Cargo.toml --locked -- report tools/rust-guardrails/tests/fixtures/sample --no-metadata --format guardrails --output "$tmp_dir/complete.json" &&
cargo run --manifest-path tools/rust-guardrails/Cargo.toml --locked -- report "$tmp_dir/empty" --no-metadata --format guardrails --output "$tmp_dir/incomplete.json" &&
python3 .github/scripts/verify-repo.py --validate-json "$tmp_dir/complete.json" --validate-json "$tmp_dir/incomplete.json" &&
sh -n install.sh scripts/run-guardrails.sh scripts/clean-cache.sh &&
git diff --check
```
Expected: `verify-repo.py` validates both emitted JSON reports (including `"skillVersion": "1.7.0"`), all Markdown links, 2 companion skills, frontmatter, and installer roster parity; `sh -n` and `git diff --check` exit `0`.
