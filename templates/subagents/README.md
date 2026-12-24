# Optional Rust Subagent Templates

Portable, opt-in subagent definitions paired with [references/subagents.md](../../references/subagents.md) and [references/agent-workflow.md](../../references/agent-workflow.md).

## Roles

- `rust-auditor.md` — read-only investigator for crate/workspace audits (`disallowedTools: Write, Edit, NotebookEdit`; inherits MCP/LSP).
- `rust-implementer.md` — scoped implementer/refactorer in an isolated Git worktree (`isolation: worktree`, enforces `--write-scope` and `--no-update-baseline`; inherits MCP/LSP).
- `rust-reviewer.md` — clean-context adversarial reviewer (`disallowedTools: Write, Edit, NotebookEdit`; inspects only base rev, diff, oracle, and checks).

## Usage

- **Claude Code:** copy the files you want into the project's `.claude/agents/` (or `~/.claude/agents/` for personal use). No `model:` or `tools:` allowlist is hardcoded, so each agent inherits your configured model, MCP servers, and LSP tools (`rust-analyzer`). Include the resolved skill path (`<skill-dir>`) in the brief's `Base & Rules:` or `Verify:` line so standalone agents can locate `SKILL.md` and `scripts/run-guardrails.sh`.
- **Antigravity / Codex / Cursor / other hosts:** copy the Markdown body below the YAML frontmatter into your subagent system/task prompt and attach the 6-field brief from [references/agent-workflow.md](../../references/agent-workflow.md#worker-brief-contract).

These files are opt-in templates; installing the skill never modifies `.claude/agents/` automatically.
