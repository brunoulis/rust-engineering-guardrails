# Single-Thread State, Async Executors, and Performance

Use this reference when writing entity updates, event listeners, async tasks, streaming data pipelines, virtualized lists, `gpui-fast` views, or performance investigations.

## Single-Thread Foreground Invariant

GPUI runs `App`, `Window`, entities, and `render()` on a single foreground UI thread. Keep parameter conventions consistent so borrow scopes stay obvious:

- Pass `&App` for read-only access and `&mut App` for mutations.
- Place `window: &mut Window` **before** `cx` (`&mut Context<Self>` or `&mut App`).
- Name the receiver binding `this` inside closures (`cx.listener(|this, event, window, cx| ...)`), reserving `cx` strictly for the GPUI context.

## Double-Lease Prevention (`GPUI-STATE-01` — P0 · `Test` + `Review`)

GPUI leases each `Entity<T>` exclusively during updates. Violating the lease panics at runtime:

- **Never re-enter `entity.update()` or call `entity.read()` on the same `Entity<T>` handle** from inside its own update closure.
- **Never reuse an outer borrowed `cx`** inside a nested closure; always use the **shadowed inner `cx`** provided by the closure.
- Operate directly on `this` / `&mut self`. When an action must trigger focus changes, close overlays, or mutate another entity that may re-enter the current one, defer it outside the active borrow with `cx.defer(...)` or `cx.defer_in(window, ...)`.

## Zero-Panic UI Paths (`GPUI-ERR-01` — P0 · `Enforced` (opt-in Clippy `unwrap_used`/`expect_used`) + `Review` + `Test`)

- **Never call `.unwrap()`, `.expect()`, or unchecked `cx.global::<T>()` / `remove_global::<T>()`** on UI callbacks, I/O, network, subprocess, path tessellation, atlas/texture lookup, or async handle updates.
- Use `cx.try_global::<T>()` when global initialization order or teardown is not statically guaranteed.
- Check `if let Ok(path) = path.build()` on `PathBuilder` tessellation rather than unwrapping geometry built from dynamic inputs.
- Treat atlas and texture lookups as fallible `Option` misses (skip or log cleanly instead of crashing a frame).
- Handle `Result` returned by `WeakEntity::update` and `AsyncWindowContext::update`—a closed window or dropped entity is a normal lifecycle event, not an invariant breach.

## `render()` / `prepaint()` Purity (`GPUI-STATE-02` — P0 · `Review` + `Test`)

- **Never call** `entity.update()`, `cx.notify()`, `cx.subscribe()`, `cx.observe()`, `cx.spawn()`, `focus()`, disk/network I/O, RPC, or full Markdown parsing inside `render()`.
- **Never mutate unrelated application state inside `prepaint()`.** Restrict `prepaint()` to layout-dependent geometry, hitbox registration, and scroll/paint preparation for the current frame.
- Move side effects into constructors, event handlers, debounced tasks, or background workers that feed pre-computed state back into the entity.

## `Subscription` and `Task<T>` Ownership (`GPUI-LIFE-01` — P0 · `Test` + `Review`)

Dropping a `Subscription` unsubscribes immediately; dropping a `Task<T>` cancels it immediately.

- **Never drop `Subscription` or `Task<T>` in a local variable.** Store subscriptions in `_subscriptions: Vec<Subscription>` (or named fields) on the owning `Entity`, and store replaceable work in `inflight_task: Option<Task<()>>` so starting a new request cancels the previous one deterministically.
- Call `.detach()` or `.detach_and_log_err(cx)` **only** when work is explicitly intended to outlive the owning view (e.g., fire-and-forget persistence or window opening).
- In embedded hosts where a task can outlive a dropped `App`, convert it via **`.fallible()`** before awaiting or blocking (see `embedded-flutter-and-overlays.md`).

## Executors, Cancellation, and Weak Captures (`GPUI-ASYNC-01` — P1 · `Review` + `Test`)

| Work Kind | Correct Executor | Prohibited Pattern |
| --- | --- | --- |
| Quick state transition, UI update after await | `cx.spawn` / `cx.spawn_in` (UI thread) | Running heavy parsing, compression, hashing, or loops on `cx.spawn` |
| CPU-bound compute (parsing, diffing, image decode) | `cx.background_spawn` | Spawning raw `std::thread` bypassing GPUI executors |
| Tokio ecosystem I/O (HTTP, WebSockets, gRPC, async DB) | `gpui_tokio` bridge (verify crate/API per `GPUI-API-01`) | Blocking GPUI's shared background executor threads with Tokio I/O or sync waits |

- **Never capture strong `Entity<T>` handles in long-lived tasks or callbacks** (creates reference cycles and leaks closed views). Capture `WeakEntity<T>` (via `cx.weak_entity()` / `entity.downgrade()`) and exit cleanly when `upgrade()` or `update()` reports the entity is gone.
- **Prevent stale-result races:** maintain a monotonic `operation_id: u64` plus a mutually exclusive state machine (`Idle` / `Loading { id }` / `Ready` / `Failed`) on the entity. Increment `operation_id` on every new request or cancellation and discard any completion whose `id` does not match the current state.

## Streaming, Batching, and Bounded Buffers (`GPUI-ASYNC-02` — P1 · `Review` + `Test`)

- **Never call `cx.notify()` once per message** on high-frequency telemetry, logs, or token streams.
- **Never grow unbounded queues or history buffers** (`Vec`, unbounded channels). Use bounded channels and capped `VecDeque` ring buffers with an explicit drop/coalesce policy.
- Wait for the first item with `rx.recv_async().await`, then drain all immediately available items in a tight `while let Ok(item) = rx.try_recv()` loop (applying an upper batch cap if needed to protect frame budgets), update the model once, and emit **one `cx.notify()` per batch**.
- For push-driven overlays, compare the **formatted display model (`PartialEq`)** before calling `cx.notify()` so unchanged values never schedule a redraw or wake the display link.

## Virtualized Lists and Incremental State (`GPUI-LIST-01` — P1 · `Test` + `Review`)

- **Never render large or unbounded lists, tables, or logs as plain `div().children(...)` stacks.**
  - Fixed-height rows: use `uniform_list` with a retained `UniformListScrollHandle`.
  - Variable-height rows: use `list` with a retained `ListState` (or the component library's virtual list/table).
- **Never reset `ListState` on every streaming token or incremental append.** Splice/invalidate only changed row heights incrementally so scroll anchoring and measured height caches remain intact.
- Filter and search at the **model layer** (or background thread for large catalogs), never inside `render()`.

## `gpui-fast` Caveats

When the manifest enables `gpui-fast` (`default-features = false` + explicit layers, no `gpui-pre` unification):

- **Explicit invalidation:** subtree reuse skips unchanged work, so any mutation of **untracked external state** (foreign host state, globals outside GPUI observers, locale changes) must call `cx.notify()` or `cx.refresh_windows()` explicitly.
- **List caching:** `LIST_LAYERS` stays disabled by design; rely on virtualization and retained `ListState`, not layer caching assumptions.
- **Tile budget:** plan for up to a 64 MB tile budget per window (verify exact constant/configuration in the resolved `gpui-fast` source per `GPUI-API-01`).

## Evidence-Based Performance Reporting

- **Never cite informal benchmarks or another machine's frame times as universal guarantees.**
- Profile first (CPU sampling, allocation tracking, or GPUI profiler when enabled) and compare **before vs after** on the exact same workload, feature flags, build profile (release), hardware, and display refresh rate across repeated runs.
- Report **headless CPU paint time**, **GPU execution**, and **OS compositor presentation** separately. Headless frame budgets prove CPU work fits—not that a platform compositor sustains 120/240 Hz live presentation.
