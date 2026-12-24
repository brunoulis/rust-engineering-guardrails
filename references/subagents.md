# Subagent roles, isolation and lifecycle

Use this reference when dispatching subagents under [agent-workflow](agent-workflow.md). Stay single-agent for focused single-module edits. Ready-to-copy opt-in definitions live in [templates/subagents/](../templates/subagents/README.md).

## Role catalog

Every subagent starts with a clean or narrow context and loads only the minimum skill files for its role.

| Role | Access | Minimum skill files to read | Allowed work & checks | Required return shape |
| --- | --- | --- | --- | --- |
| `rust-auditor` | Read-only | `SKILL.md`, `modes/audit.md`, `rust/RULES.md` | Inspect manifests/code; run `report . --format agent` (never `gate`, `--with clippy`, or `--with llvm-lines` unless explicitly authorized on trusted code); leave zero files behind | Summary + findings table (`file:line`, severity, confidence, trigger, smallest fix) + uncovered scope |
| `rust-implementer` | Write (isolated worktree) | `SKILL.md`, active mode (`modes/implement.md` or `modes/refactor.md`), `rust/RULES.md`, **at most 1** domain reference named in the brief | Edit only inside `--write-scope`; patch code and focused tests together; run `gate` with repeatable `--write-scope` + `--base` + `--no-update-baseline` | 5-line deliverable (`Scope`, `Change`, `Checks`, `Perf`, `Risks`) + `file:line` evidence, **or** `BLOCKED` |
| `rust-reviewer` | Read-only (fresh context) | `SKILL.md`, `rust/RULES.md` | Inspect only base rev, diff, affected call paths, oracle, and check outputs; seek counterexamples and missing tests | Verdict (`GO \| GO WITH RISKS \| NO-GO`) + attributed findings table (`introduced / pre-existing / unknown`) + checks reviewed |

## Information boundary (parent ↔ subagent)

Control what crosses the boundary so workers stay lean and reviewers stay unanchored.

| Direction | Must pass | Must NOT pass |
| --- | --- | --- |
| Coordinator → `rust-auditor` | Root/crate paths, profile (`service`/`engine`/`library`/`ffi`/`prototype`), `rust/RULES.md`, concrete audit questions | Leading hypotheses, full session transcript |
| Coordinator → `rust-implementer` | Exact 6-field brief from [worker brief contract](agent-workflow.md#worker-brief-contract) + at most 1 domain reference path | Sibling workers' unrelated diffs, files outside scope, raw `--format json`/`markdown`/`guardrails` dumps |
| Coordinator → `rust-reviewer` | Base SHA/ref, `git diff`, oracle/invariants, and actual commands/results run | Implementer rationale, excuses, or "looks good" conclusions |
| Subagent → Coordinator | 5-line deliverable, structured findings table, or 4-line `BLOCKED` packet with exact `file:line` citations | Raw JSON/SARIF/Markdown tool dumps, step-by-step narration |

## Lifecycle: `BLOCKED` escalation and resume vs. respawn

### When to stop and return `BLOCKED`

A `rust-implementer` MUST stop and return `BLOCKED` instead of improvising when:

- The fix requires editing a shared type, trait, error enum, `Cargo.toml`, `Cargo.lock`, or any file outside its `--write-scope`.
- A pre-existing test or compile error outside its scope prevents a clean pass.
- A required toolchain/dependency is missing, or `gate` prints `stalled:`.

Never self-widen `--write-scope`, add `#[ignore]`, weaken assertions, delete `.rust-guardrails/gate-baseline.json`, or touch shared manifests to force a green run. Return this exact 4-line packet:

```text
Status:   BLOCKED
Need:     <exact file, shared contract, or precondition outside write-scope>
Evidence: <file:line or exact command + failing line>
Options:  <1-2 concrete choices for the coordinator; zero out-of-scope edits made>
```

### Resume vs. respawn

| Situation | Action | Why |
| --- | --- | --- |
| Implementer missed an edge case, test, or Clippy fix inside its own slice | **Resume the same `rust-implementer`** | Reuses already-loaded module context with lower token cost |
| Transitioning from implementation to adversarial review | **Always spawn a fresh `rust-reviewer`** | Prevents confirmation bias; never ask an implementer to review itself |
| Worker went down a dead-end approach or hit context churn | **Spawn a fresh `rust-implementer`** against a clean worktree | Clears anchored assumptions and partial workarounds |

## Harness adapter map

| Harness | How to wire the 3 roles |
| --- | --- |
| **Claude Code** | Copy `rust-*.md` from [templates/subagents/](../templates/subagents/README.md) into `.claude/agents/` (project) or `~/.claude/agents/` (personal). `rust-implementer` uses `isolation: worktree`; `rust-auditor` and `rust-reviewer` disallow `Write`, `Edit`, and `NotebookEdit` while omitting `tools:` so MCP/LSP tools are inherited. Pass the resolved `<skill-dir>` path in the brief's `Base & Rules:` or `Verify:` line. |
| **Antigravity** | Use `invoke_subagent` with `TypeName: "research"` for read-only `rust-auditor` and `rust-reviewer` (paste the role checklist + brief); use `define_subagent` (or `self`) with `Workspace: "share"` or `"branch"` for parallel `rust-implementer` workers. |
| **Codex / Cursor / other harnesses** | Paste the body of the matching template in `templates/subagents/` plus the 6-field brief into the subagent task prompt. Use a read-only sandbox for `auditor`/`reviewer` and an isolated Git worktree for parallel `implementer` runs. |

## Rust-specific subagent guardrails

- **Navigation:** prefer `rust-analyzer` (when available) over broad text searches for callers, trait impls, and receiver types.
- **Tight RAM & `target/` locks:** each worktree carries its own `target/`. Pass `--low-memory` (implies `--jobs 1`) via `<skill>/scripts/run-guardrails.sh` and serialize concurrent `gate` runs on constrained machines—or let workers run scoped `cargo check`/tests while the coordinator serializes `gate`.
- **Baseline ownership:** only the coordinator updates `.rust-guardrails/gate-baseline.json`; every worker passes `--no-update-baseline`.
- **Tool-governed ports (`rust-anything` / `fast-anything`):** keep worker `--write-scope` strictly to the port's writable file (`src/port.rs`, or `src/lib.rs` for Python/Node fast-anything ports). The coordinator runs `rust-guardrails gate .` at the repository root after integration so `port-overlap` and `fast-anything-sync` run.
