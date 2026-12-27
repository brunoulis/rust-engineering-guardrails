# Install Rust Engineering Guardrails

Install the full 3-skill suite or only the skills needed by the project. By default, the installer installs `rust-engineering-guardrails` together with the two self-contained GPUI companion skills (`rust-gpui-guardrails` and `rust-gpui-design-system`); pass `--core-only` or `--skill` to install a subset. This repository distributes portable, lightweight skill folders (~500 KB for the core skill before compiling the optional binary) with supporting resources; native plugin manifests and persistent mode switches are not supplied, and the one lifecycle hook ([Claude Code Stop hook](#optional-claude-code-stop-hook)) is opt-in.

## Quick start: one-command universal install

No Node.js, npm, or full git history clone is required. The installer downloads only the runtime payload (excluding `.git/`, `.github/`, `docs/`, `examples/`, `tools/rust-guardrails/target/` and `tests/`), stores **one canonical copy per selected skill** under `.agents/skills/<skill-name>/`, and creates lightweight symlinks (POSIX) or NTFS Directory Junctions (Windows, no administrator rights needed) for every detected harness.

### macOS / Linux / WSL

```sh
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh
```

With flags (note `-s --`):

```sh
# Install into the current project for specific harnesses
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --project . --agent claude-code,cursor

# Install only the core Rust skill (skip GPUI companion skills)
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --core-only

# Install specific skills from the suite, or list available suite skills
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --skill rust-gpui-guardrails,rust-gpui-design-system
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --list-skills

# Preview detected harnesses and RAM profile without writing
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --dry-run

# Build the optional auditor binary and auto-delete its target/ build cache
curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh -s -- --with-tool
```

### Windows (PowerShell 5.1+ / 7+)

```powershell
irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
```

With environment overrides (when piping to `iex`):

```powershell
$env:RUST_RAILS_SCOPE="project"; $env:RUST_RAILS_AGENTS="claude-code,cursor"; irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex

# Core skill only, or selected suite skills via environment overrides
$env:RUST_RAILS_CORE_ONLY="1"; irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
$env:RUST_RAILS_SKILLS="rust-gpui-guardrails,rust-gpui-design-system"; irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
```

Or run the script directly with parameters (`-Project . -Agent claude-code,cursor`, `-All`, `-CoreOnly`, `-Skill rust-gpui-guardrails,rust-gpui-design-system`, `-ListSkills`, `-Copy`, `-WithTool`, `-CleanCache`, `-Jobs 1`, `-DryRun`, `-ListAgents`, `-Uninstall`, `-Force`).

> **Note:** For reproducible installs, pin a reviewed tag or commit with `--ref <tag-or-sha>` (or `$env:RUST_RAILS_REF`). Local improvements are not available remotely until pushed.

## Supported harnesses and directories

| Harness | `--agent` ID (aliases) | Personal directory (default) | Project directory (`--project`) |
|---|---|---|---|
| Universal standard (Codex, Antigravity) | `agents` (`codex`, `antigravity`) | `~/.agents/skills/rust-engineering-guardrails/` | `.agents/skills/rust-engineering-guardrails/` |
| Claude Code | `claude-code` (`claude`) | `~/.claude/skills/rust-engineering-guardrails/` | `.claude/skills/rust-engineering-guardrails/` |
| Cursor | `cursor` | `~/.cursor/skills/rust-engineering-guardrails/` | `.cursor/skills/rust-engineering-guardrails/` |
| Gemini CLI | `gemini-cli` (`gemini`) | `~/.gemini/skills/rust-engineering-guardrails/` | `.gemini/skills/rust-engineering-guardrails/` |
| OpenCode | `opencode` | `${XDG_CONFIG_HOME:-~/.config}/opencode/skills/rust-engineering-guardrails/` | `.opencode/skills/rust-engineering-guardrails/` |
| Windsurf | `windsurf` | `~/.codeium/windsurf/skills/rust-engineering-guardrails/` | `.windsurf/skills/rust-engineering-guardrails/` |
| GitHub Copilot | `copilot` (`github-copilot`) | `~/.copilot/skills/rust-engineering-guardrails/` | `.github/skills/rust-engineering-guardrails/` |
| Hermes Agent | `hermes` (`hermes-agent`) | `${HERMES_HOME:-~/.hermes}/skills/rust-engineering-guardrails/` | `.hermes/skills/rust-engineering-guardrails/` |
| Roo Code | `roo` (`roo-code`) | `~/.roo/skills/rust-engineering-guardrails/` | `.roo/skills/rust-engineering-guardrails/` |
| Cline | `cline` | `~/.cline/skills/rust-engineering-guardrails/` | `.cline/skills/rust-engineering-guardrails/` |

Project paths are relative to the **consuming project**, not this source repository. Companion skills (`rust-gpui-guardrails`, `rust-gpui-design-system`) install into sibling `<skill-name>/` directories under the same harness skill root. The installer records `.install-manifest` inside each canonical directory and refuses to overwrite an unmanaged existing directory unless `--force` (`-Force`) is passed.

### Installer options

| Flag (`install.sh` / `install.ps1`) | Purpose |
|---|---|
| `--global` / `-Global` | Install for the current user (default) |
| `--project [dir]` / `-Project <dir>` | Install into a project directory |
| `--agent <csv>` / `-Agent <csv>` | Target specific harnesses (repeatable) |
| `--all` / `-All` | Link/junction all supported harnesses |
| `--core-only` / `-CoreOnly` | Install or uninstall only `rust-engineering-guardrails` |
| `--skill <csv>` / `-Skill <csv>` | Target specific suite skills (repeatable; conflicts with `--core-only` / `-CoreOnly`) |
| `--list-skills` / `-ListSkills` | Show core and companion skills in this suite |
| `--copy` / `-Copy` | Copy files into each harness instead of symlinking/junctioning |
| `--with-tool` / `-WithTool` | Build `tools/rust-guardrails` (`--release --locked`) if Cargo exists, free RAM >= 1024 MB and free disk >= 1024 MB; promotes binary to `bin/` and deletes `target/` |
| `--clean-cache` / `-CleanCache` | Delete any leftover `tools/rust-guardrails/target/` cache inside the canonical install |
| `--jobs <N>` / `-Jobs <N>` | Override detected Cargo build jobs (>= 1) |
| `--ref <ref>` / `-Ref <ref>` | Branch, tag, or commit to fetch (default: `main`) |
| `--source <dir>` / `-Source <dir>` | Install from a local directory (offline/CI) |
| `--dry-run` / `-DryRun` | Show RAM profile and planned actions without writing |
| `--list-agents` / `-ListAgents` | List harnesses, detection status and paths |
| `--uninstall` / `-Uninstall` | Remove only managed links/junctions and canonical dir |
| `--force` / `-Force` | Overwrite unmanaged existing dirs or bypass `--with-tool` RAM/disk guards |

## Memory-safe and disk-cache-safe behavior

Both installers and the bundled wrapper scripts (`scripts/run-guardrails.sh`, `scripts/run-guardrails.ps1`) inspect live system RAM (`MemAvailable` on Linux, `sysctl` + `vm_stat` on macOS, `Win32_OperatingSystem` on Windows) and free disk space:

| Profile | Condition | `CARGO_BUILD_JOBS` / `RUST_TEST_THREADS` | `CARGO_INCREMENTAL` | Auditor flag |
|---|---|---|---|---|
| `low` | Free < 2048 MB **or** total <= 8192 MB | `1` | `0` (off) | `--low-memory` |
| `medium` | 2048–6143 MB free and total > 8192 MB | `2` | default | `--jobs 2` |
| `high` | Free >= 6144 MB and total > 8192 MB | `4` | default | `--jobs 4` |

- **Zero leftover skill build cache:** `--with-tool` (and lazy builds in `scripts/run-guardrails.sh` / `run-guardrails.ps1`) compile with `CARGO_INCREMENTAL=0`, promote the release binary to `<skill>/bin/rust-guardrails[.exe]`, and **immediately delete** `<skill>/tools/rust-guardrails/target/`.
- **RAM & disk guards before execution:**
  - POSIX: `<skill>/scripts/run-guardrails.sh report <crate> --format agent`
  - Windows: `<skill>\scripts\run-guardrails.ps1 report <crate> --format agent`
  - Refuses to start with exit `75` if free RAM < 1024 MB (lazy build), < 768 MB (build-backed `gate` / `report --with`), or < 256 MB (static scan), or if free disk < 1024 MB before any Cargo build. Notices go to `stderr` so `stdout` stays valid for JSON/SARIF/agent output.
  - The auditor binary itself also supports `--jobs N` and `--low-memory` directly on `report` and `gate`.
- **Clean Cargo compilation caches safely (lifecycle & LRU budget):**
  ```sh
  # Recommended periodic sweep: 14-day retention + 25 GB LRU cap (preview first)
  <skill>/scripts/clean-cache.sh ~/Development --sweep --dry-run
  <skill>/scripts/clean-cache.sh ~/Development --sweep

  # Custom retention & budget + stale global Cargo registry/git checkouts
  <skill>/scripts/clean-cache.sh ~/Development --older-than-days 14 --budget-gb 25 --include-cargo-cache

  # Default quick trim: target/*/incremental, target/doc and leftover skill target/ (keeps binaries)
  <skill>/scripts/clean-cache.sh /path/to/workspace

  # Full cleanup of Cargo target/ directories (only where a sibling Cargo.toml exists)
  <skill>/scripts/clean-cache.sh /path/to/workspace --all --if-over-mb 4096
  ```
  - Inactive projects (`>= N` days old) lose their entire `target/`; active projects keep their warm cache and only prune stale entries in `deps/`, `build/`, `incremental/`, `doc/`, `flycheck*` and `rust-analyzer`.
  - `--budget-gb` (or `--budget-mb`) evicts the **least-recently-used** `target/` directories first until total usage fits within the cap, leaving active projects untouched.
  - `--include-cargo-cache` cleans regenerable `$CARGO_HOME/registry/src` and `$CARGO_HOME/git/checkouts` (respecting `--older-than-days`); it never touches `bin/`, `credentials*` or `config.toml`.
  - On Windows, use `<skill>\scripts\clean-cache.ps1` with `-Sweep`, `-OlderThanDays`, `-BudgetGb`, `-IncludeCargoCache`, `-DryRun`, `-All`, `-IfOverMb`, or `-SkillOnly`. You can also invoke it via `scripts/run-guardrails.sh clean-cache ...`. It never follows symlinks and never deletes a `target/` directory without a sibling `Cargo.toml`.

## Alternative A: skills CLI

The [skills CLI 1.8.1](https://github.com/vercel-labs/skills/tree/v1.8.1) requires Node >=22.20.0. This optional installer dependency is separate from the language's own toolchain. From the consuming project, replace the quoted path with a clean checkout of this skill:

```sh
npx --yes skills@1.8.1 add "<absolute-path-to-clean-skill-folder>" --list
npx --yes skills@1.8.1 add "<absolute-path-to-clean-skill-folder>" --skill rust-engineering-guardrails --agent codex --copy
npx --yes skills@1.8.1 list --agent codex
```

Choose `--agent claude-code` or `--agent hermes-agent` for those hosts. Add `--global` only for an intentional personal installation. `--copy` avoids relying on symlink privileges. Do not use `--all` to install unrelated skills/agents.

## Alternative B: manual portable folder installation

Copy the clean folder to one destination above, with `SKILL.md` directly inside `rust-engineering-guardrails/`. Do not copy only `SKILL.md` or nest the repository folder twice. This route needs no Node/npm and does not run the bundled tools. Do not ship `.git`, `target/`, build outputs, caches, `node_modules`, credentials or external audit corpora.

## Confirm discovery and language scope

Refresh the host's skill list or start a new session if needed. Verify the installed file, exact skill name and relevant references. Then request:

> Use `rust-engineering-guardrails`. Review this Rust crate in audit mode. Check resolved versions, features, ownership, errors and task lifetimes. Keep compiler-based deep analysis opt-in; report what was not checked.

Scope: Rust crates, workspaces, ownership, errors, concurrency, safety and measured performance. Preserve the project's features, targets and MSRV; do not impose C++ or Flutter patterns.

A successful file copy or CLI listing proves placement, not that a running host loaded or followed the instructions. Check the host's skill picker/explicit invocation and inspect its response.

## Optional tool preparation

The instructions need no Rust toolchain. The optional auditor currently declares Rust 1.96 as its MSRV. Prefer `install.sh --with-tool` (or `scripts/run-guardrails.sh`, which builds lazily and cleans `target/`). Manual build from source:

```sh
cargo build --manifest-path tools/rust-guardrails/Cargo.toml --locked --release
cargo test --manifest-path tools/rust-guardrails/Cargo.toml --locked
```

## Optional Claude Code Stop hook

Instructions can be skipped; a hook cannot. With this one, when Claude is about to finish and Rust files differ from `HEAD` without a full `gate` pass on exactly that source, Claude is asked to run the gate. The hook itself only reads Git and the gate's history. It never builds or runs project code.

Build the binary (`install.sh --with-tool`, or any first run of `scripts/run-guardrails.sh`), then print the settings for it:

```sh
<skill>/bin/rust-guardrails stop-hook --settings
```

Merge the printed `hooks` entry into the project's `.claude/settings.local.json`, or into `~/.claude/settings.json` for every project. The path is absolute and specific to this machine, so do not commit it. Check it with `/hooks`; delete the entry to turn it off.

It asks once per state of the source, and stays silent while Claude continues because of a Stop hook, plans, or waits for background work, and after the gate reports `stalled:`. It does not see changes that are already committed. It is not in the `SKILL.md` frontmatter because `hooks` is a Claude Code field outside the [Agent Skills](https://agentskills.io/specification) standard, and uploads to claude.ai reject such fields.

For Rust navigation and diagnostics in Claude Code, the official [`rust-analyzer-lsp`](https://code.claude.com/docs/en/plugins/code-intelligence) plugin works alongside this skill.

## Optional subagent templates

For hosts that support custom subagents, [templates/subagents/](templates/subagents/README.md) provides three opt-in role definitions (`rust-auditor`, `rust-implementer`, `rust-reviewer`) paired with [references/subagents.md](references/subagents.md). In Claude Code, copy the desired files into `.claude/agents/` (project) or `~/.claude/agents/` (personal); on Antigravity, Codex, or Cursor, paste the role body with the 6-field brief. Installing the skill never writes to `.claude/agents/` automatically.

## Optional project routing and maintenance

If persistent project guidance is wanted, merge the language-scoped paragraph from [the routing template](templates/always-on-agent-rule.md) into the existing `AGENTS.md`/`CLAUDE.md` or supported host configuration. Preserve existing instructions.

- **Update:** re-run the same one-command installer (it refreshes only managed files under the canonical directory and preserves symlinks/junctions). Review diff/ref changes first if pinning versions.
- **Uninstall:** run `install.sh --uninstall` (or `install.ps1 -Uninstall`), adding `--project <dir>` for a project installation. Only managed links/junctions and the canonical directory are removed; sibling skills and project files remain untouched.

## Basis and verification limits

The distribution pattern is informed by [Ponytail installation](https://github.com/DietrichGebert/ponytail/blob/main/INSTALL.md) and [agent portability](https://github.com/DietrichGebert/ponytail/blob/main/docs/agent-portability.md): shared skill content with host-specific installation. Ponytail's plugin commands require its adapters; they are not commands for this repository.

Core paths checked against official [Codex](https://learn.chatgpt.com/docs/build-skills), [Claude Code](https://code.claude.com/docs/en/skills), [Hermes](https://hermes-agent.nousresearch.com/docs/user-guide/features/skills/) and [skills 1.8.1](https://github.com/vercel-labs/skills/blob/v1.8.1/docs/commands.md) documentation. Host discovery and OS support must be reported separately from an installer smoke test.
