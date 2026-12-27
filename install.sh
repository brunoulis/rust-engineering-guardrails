#!/bin/sh
set -eu

# Universal one-command, memory-safe installer for the rust-engineering-guardrails 3-skill suite.
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.sh | sh
#   curl -fsSL ... | sh -s -- --project . --agent claude-code,cursor
#   curl -fsSL ... | sh -s -- --core-only
#   curl -fsSL ... | sh -s -- --skill rust-gpui-guardrails,rust-gpui-design-system
#
# Never reads interactively from stdin (safe for `curl ... | sh`).

CORE_SKILL="rust-engineering-guardrails"
COMPANION_SKILLS="rust-gpui-guardrails rust-gpui-design-system"
ALL_SKILLS="$CORE_SKILL $COMPANION_SKILLS"
REPO_OWNER="brunoulis"
REPO_NAME="rust-engineering-guardrails"
DEFAULT_REF="main"
MIN_TOOL_AVAIL_MB=1024
MIN_FREE_DISK_MB=1024
MANIFEST_NAME=".install-manifest"

scope="${RUST_RAILS_SCOPE:-global}"
project_dir="${RUST_RAILS_PROJECT:-.}"
requested_agents="${RUST_RAILS_AGENTS:-}"
requested_skills="${RUST_RAILS_SKILLS:-}"
core_only="${RUST_RAILS_CORE_ONLY:-0}"
install_all="${RUST_RAILS_ALL:-0}"
use_copy="${RUST_RAILS_COPY:-0}"
with_tool="${RUST_RAILS_WITH_TOOL:-0}"
ref="${RUST_RAILS_REF:-$DEFAULT_REF}"
source_dir="${RUST_RAILS_SOURCE:-}"
jobs_override="${RUST_RAILS_JOBS:-}"
force="${RUST_RAILS_FORCE:-0}"
dry_run=0
list_agents=0
list_skills=0
skill_flag_seen=0
uninstall=0
clean_cache=0

tmp_root=""

cleanup() {
  if [ -n "$tmp_root" ] && [ -d "$tmp_root" ]; then
    rm -rf "$tmp_root"
  fi
}
trap cleanup EXIT INT TERM HUP

usage() {
  cat <<'EOF'
Install rust-engineering-guardrails (universal, zero-Node, memory-safe).

Usage:
  install.sh [options]

Options:
  --global                Install for the current user (default)
  --project [dir]         Install into a project directory (default: .)
  --agent <list>          Comma-separated agents (repeatable).
                          Aliases: codex/antigravity -> agents, hermes-agent -> hermes
  --all                   Install links for all supported harnesses
  --core-only             Install/uninstall only rust-engineering-guardrails
  --skill <list>          Comma-separated suite skills (repeatable; conflicts with --core-only)
  --list-skills           Show core and companion skills in this suite
  --copy                  Copy files into each harness instead of symlinking
  --with-tool             Build tools/rust-guardrails (--release --locked) if safe (core only),
                          then promote binary to bin/ and delete target/ cache
  --clean-cache           Remove any leftover tools/rust-guardrails/target/ cache (core only)
  --jobs <N>              Override detected Cargo build jobs (>= 1)
  --ref <git-ref>         Branch, tag, or commit to download (default: main)
  --source <dir>          Install from a local directory instead of downloading
  --dry-run               Print planned actions and detected RAM without writing
  --list-agents           Show supported harnesses and target paths
  --uninstall             Remove managed suite installations and symlinks only
  --force                 Overwrite an unmanaged existing skill directory, or
                          bypass the --with-tool low-RAM guard
  -h, --help              Show this help

Environment overrides:
  RUST_RAILS_SCOPE (global|project), RUST_RAILS_PROJECT, RUST_RAILS_AGENTS,
  RUST_RAILS_SKILLS, RUST_RAILS_CORE_ONLY, RUST_RAILS_ALL, RUST_RAILS_COPY,
  RUST_RAILS_WITH_TOOL, RUST_RAILS_REF, RUST_RAILS_SOURCE, RUST_RAILS_JOBS,
  RUST_RAILS_FORCE
EOF
}

resolve_abs() {
  target=$1
  if [ -d "$target" ]; then
    (cd "$target" && pwd -P)
  else
    parent=$(dirname "$target")
    base=$(basename "$target")
    if [ -d "$parent" ]; then
      printf '%s/%s\n' "$(cd "$parent" && pwd -P)" "$base"
    else
      printf '%s\n' "$target"
    fi
  fi
}

normalize_agent() {
  case "$1" in
    agents|codex|antigravity) printf 'agents' ;;
    claude|claude-code) printf 'claude-code' ;;
    cursor) printf 'cursor' ;;
    gemini|gemini-cli) printf 'gemini-cli' ;;
    opencode) printf 'opencode' ;;
    windsurf) printf 'windsurf' ;;
    copilot|github-copilot) printf 'copilot' ;;
    hermes|hermes-agent) printf 'hermes' ;;
    roo|roo-code) printf 'roo' ;;
    cline) printf 'cline' ;;
    *) printf '' ;;
  esac
}

ALL_AGENTS="agents claude-code cursor gemini-cli opencode windsurf copilot hermes roo cline"

agent_target_dir() {
  agent=$1
  sc=$2
  proj=$3
  sname=$4
  xdg="${XDG_CONFIG_HOME:-$HOME/.config}"
  hermes_home="${HERMES_HOME:-$HOME/.hermes}"
  if [ "$sc" = "project" ]; then
    case "$agent" in
      agents) printf '%s/.agents/skills/%s' "$proj" "$sname" ;;
      claude-code) printf '%s/.claude/skills/%s' "$proj" "$sname" ;;
      cursor) printf '%s/.cursor/skills/%s' "$proj" "$sname" ;;
      gemini-cli) printf '%s/.gemini/skills/%s' "$proj" "$sname" ;;
      opencode) printf '%s/.opencode/skills/%s' "$proj" "$sname" ;;
      windsurf) printf '%s/.windsurf/skills/%s' "$proj" "$sname" ;;
      copilot) printf '%s/.github/skills/%s' "$proj" "$sname" ;;
      hermes) printf '%s/.hermes/skills/%s' "$proj" "$sname" ;;
      roo) printf '%s/.roo/skills/%s' "$proj" "$sname" ;;
      cline) printf '%s/.cline/skills/%s' "$proj" "$sname" ;;
    esac
  else
    case "$agent" in
      agents) printf '%s/.agents/skills/%s' "$HOME" "$sname" ;;
      claude-code) printf '%s/.claude/skills/%s' "$HOME" "$sname" ;;
      cursor) printf '%s/.cursor/skills/%s' "$HOME" "$sname" ;;
      gemini-cli) printf '%s/.gemini/skills/%s' "$HOME" "$sname" ;;
      opencode) printf '%s/opencode/skills/%s' "$xdg" "$sname" ;;
      windsurf) printf '%s/.codeium/windsurf/skills/%s' "$HOME" "$sname" ;;
      copilot) printf '%s/.copilot/skills/%s' "$HOME" "$sname" ;;
      hermes) printf '%s/skills/%s' "$hermes_home" "$sname" ;;
      roo) printf '%s/.roo/skills/%s' "$HOME" "$sname" ;;
      cline) printf '%s/.cline/skills/%s' "$HOME" "$sname" ;;
    esac
  fi
}

is_known_skill() {
  case " $ALL_SKILLS " in
    *" $1 "*) return 0 ;;
    *) return 1 ;;
  esac
}

append_unique_skill() {
  cand=$1
  case " $selected_skills " in
    *" $cand "*) ;;
    *) selected_skills="${selected_skills:+$selected_skills }$cand" ;;
  esac
}

skill_in_selection() {
  cand=$1
  case " $selected_skills " in
    *" $cand "*) return 0 ;;
    *) return 1 ;;
  esac
}

agent_detected() {
  agent=$1
  xdg="${XDG_CONFIG_HOME:-$HOME/.config}"
  hermes_home="${HERMES_HOME:-$HOME/.hermes}"
  case "$agent" in
    agents) return 0 ;;
    claude-code)
      [ -d "$HOME/.claude" ] || command -v claude >/dev/null 2>&1 ;;
    cursor)
      [ -d "$HOME/.cursor" ] || command -v cursor >/dev/null 2>&1 ;;
    gemini-cli)
      [ -d "$HOME/.gemini" ] || command -v gemini >/dev/null 2>&1 ;;
    opencode)
      [ -d "$xdg/opencode" ] || command -v opencode >/dev/null 2>&1 ;;
    windsurf)
      [ -d "$HOME/.codeium/windsurf" ] ;;
    copilot)
      [ -d "$HOME/.copilot" ] ;;
    hermes)
      [ -d "$hermes_home" ] || command -v hermes >/dev/null 2>&1 ;;
    roo)
      [ -d "$HOME/.roo" ] ;;
    cline)
      [ -d "$HOME/.cline" ] ;;
    *) return 1 ;;
  esac
}

detect_memory() {
  total_mb=0
  avail_mb=0

  if [ -r /proc/meminfo ]; then
    mem_out=$(awk '
      /^MemTotal:/ { total = $2 }
      /^MemAvailable:/ { avail = $2 }
      /^MemFree:/ { free = $2 }
      /^Buffers:/ { buf = $2 }
      /^Cached:/ { cache = $2 }
      END {
        if (avail == 0 && (free + buf + cache) > 0) avail = free + buf + cache
        printf "%d %d\n", int(total / 1024), int(avail / 1024)
      }
    ' /proc/meminfo 2>/dev/null || printf '0 0\n')
    parsed_total=${mem_out%% *}
    parsed_avail=${mem_out#* }
    if [ "${parsed_total:-0}" -gt 0 ] 2>/dev/null; then
      total_mb=$parsed_total
      avail_mb=${parsed_avail:-0}
    fi
  elif command -v sysctl >/dev/null 2>&1 && command -v vm_stat >/dev/null 2>&1; then
    total_bytes=$(sysctl -n hw.memsize 2>/dev/null || printf '0')
    page_size=$(sysctl -n hw.pagesize 2>/dev/null || printf '0')
    if [ "$total_bytes" -gt 0 ] 2>/dev/null; then
      total_mb=$(awk -v b="$total_bytes" 'BEGIN { printf "%d", int(b / 1048576) }')
      avail_mb=$(vm_stat 2>/dev/null | awk -v ps="$page_size" '
        BEGIN { pages = 0; psize = ps + 0 }
        /page size of [0-9]+ bytes/ {
          for (i = 1; i <= NF; i++) {
            if ($i == "of") { psize = $(i + 1) + 0 }
          }
        }
        /^Pages (free|inactive|speculative|purgeable):/ {
          val = $NF
          gsub(/\./, "", val)
          pages += val + 0
        }
        END {
          if (psize <= 0) psize = 4096
          printf "%d", int((pages * psize) / 1048576)
        }
      ')
    fi
  fi
}

compute_profile() {
  if [ "$total_mb" -le 0 ] 2>/dev/null || [ "$avail_mb" -le 0 ] 2>/dev/null; then
    mem_profile="medium"
    jobs=2
    disable_incremental=0
    return
  fi

  if [ "$avail_mb" -lt 2048 ] || [ "$total_mb" -le 8192 ]; then
    mem_profile="low"
    jobs=1
    disable_incremental=1
  elif [ "$avail_mb" -lt 6144 ]; then
    mem_profile="medium"
    jobs=2
    disable_incremental=0
  else
    mem_profile="high"
    jobs=4
    disable_incremental=0
  fi
}

append_unique_agent() {
  candidate=$1
  case " $selected_agents " in
    *" $candidate "*) ;;
    *) selected_agents="${selected_agents:+$selected_agents }$candidate" ;;
  esac
}

while [ $# -gt 0 ]; do
  case "$1" in
    --global)
      scope="global"
      shift
      ;;
    --project)
      scope="project"
      if [ $# -ge 2 ]; then
        case "$2" in
          -*) shift ;;
          *) project_dir=$2; shift 2 ;;
        esac
      else
        shift
      fi
      ;;
    --project=*)
      scope="project"
      project_dir=${1#--project=}
      shift
      ;;
    --agent)
      if [ $# -lt 2 ]; then
        printf 'Error: --agent requires a value.\n' >&2
        exit 64
      fi
      requested_agents="${requested_agents:+$requested_agents,}$2"
      shift 2
      ;;
    --agent=*)
      requested_agents="${requested_agents:+$requested_agents,}${1#--agent=}"
      shift
      ;;
    --all)
      install_all=1
      shift
      ;;
    --core-only)
      core_only=1
      shift
      ;;
    --skill)
      if [ $# -lt 2 ]; then
        printf 'Error: --skill requires a value.\n' >&2
        exit 64
      fi
      requested_skills="${requested_skills:+$requested_skills,}$2"
      skill_flag_seen=1
      shift 2
      ;;
    --skill=*)
      requested_skills="${requested_skills:+$requested_skills,}${1#--skill=}"
      skill_flag_seen=1
      shift
      ;;
    --list-skills)
      list_skills=1
      shift
      ;;
    --copy)
      use_copy=1
      shift
      ;;
    --with-tool)
      with_tool=1
      shift
      ;;
    --clean-cache)
      clean_cache=1
      shift
      ;;
    --jobs)
      if [ $# -lt 2 ]; then
        printf 'Error: --jobs requires a value.\n' >&2
        exit 64
      fi
      jobs_override=$2
      shift 2
      ;;
    --jobs=*)
      jobs_override=${1#--jobs=}
      shift
      ;;
    --ref)
      if [ $# -lt 2 ]; then
        printf 'Error: --ref requires a value.\n' >&2
        exit 64
      fi
      ref=$2
      shift 2
      ;;
    --ref=*)
      ref=${1#--ref=}
      shift
      ;;
    --source)
      if [ $# -lt 2 ]; then
        printf 'Error: --source requires a value.\n' >&2
        exit 64
      fi
      source_dir=$2
      shift 2
      ;;
    --source=*)
      source_dir=${1#--source=}
      shift
      ;;
    --dry-run)
      dry_run=1
      shift
      ;;
    --list-agents)
      list_agents=1
      shift
      ;;
    --uninstall)
      uninstall=1
      shift
      ;;
    --force)
      force=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'Error: unknown option: %s\n' "$1" >&2
      usage >&2
      exit 64
      ;;
  esac
done

case "$scope" in
  global|project) ;;
  *)
    printf 'Error: invalid scope "%s" (expected global or project).\n' "$scope" >&2
    exit 64
    ;;
esac

if [ "$scope" = "project" ]; then
  if [ ! -d "$project_dir" ]; then
    printf 'Error: project directory does not exist: %s\n' "$project_dir" >&2
    exit 64
  fi
  project_dir=$(resolve_abs "$project_dir")
fi

if [ "$list_skills" -eq 1 ]; then
  printf 'Suite skills (3 total):\n'
  printf '  %-30s (core)\n' "$CORE_SKILL"
  for s in $COMPANION_SKILLS; do
    printf '  %-30s (companion: skills/%s)\n' "$s" "$s"
  done
  exit 0
fi

case "$core_only" in
  1|true|yes) core_only=1 ;;
  *) core_only=0 ;;
esac

if [ -n "$requested_skills" ]; then
  skill_flag_seen=1
fi

if [ "$core_only" -eq 1 ] && [ "$skill_flag_seen" -eq 1 ]; then
  printf 'Error: --core-only and --skill cannot be combined.\n' >&2
  exit 64
fi

selected_skills=""
if [ "$core_only" -eq 1 ]; then
  selected_skills="$CORE_SKILL"
elif [ "$skill_flag_seen" -eq 1 ]; then
  old_ifs=$IFS
  IFS=','
  for raw in $requested_skills; do
    raw_trimmed=$(printf '%s' "$raw" | tr -d '[:space:]')
    if [ -z "$raw_trimmed" ]; then continue; fi
    if ! is_known_skill "$raw_trimmed"; then
      IFS=$old_ifs
      printf 'Error: unknown skill "%s". Run --list-skills to see valid names.\n' "$raw_trimmed" >&2
      exit 64
    fi
    append_unique_skill "$raw_trimmed"
  done
  IFS=$old_ifs
  if [ -z "$selected_skills" ]; then
    printf 'Error: --skill did not select any valid skill.\n' >&2
    exit 64
  fi
else
  selected_skills="$ALL_SKILLS"
fi

if [ "$list_agents" -eq 1 ]; then
  printf 'Supported harnesses (%s scope):\n' "$scope"
  for a in $ALL_AGENTS; do
    det="no"
    if agent_detected "$a"; then det="yes"; fi
    printf '  %-12s detected=%-3s path=%s\n' "$a" "$det" "$(agent_target_dir "$a" "$scope" "$project_dir" "$CORE_SKILL")"
  done
  exit 0
fi

detect_memory
compute_profile

if [ -n "$jobs_override" ]; then
  case "$jobs_override" in
    ''|*[!0-9]*)
      printf 'Error: --jobs must be a positive integer.\n' >&2
      exit 64
      ;;
  esac
  if [ "$jobs_override" -lt 1 ]; then
    printf 'Error: --jobs must be >= 1.\n' >&2
    exit 64
  fi
  jobs=$jobs_override
fi

selected_agents="agents"
if [ "$install_all" -eq 1 ]; then
  for a in $ALL_AGENTS; do
    append_unique_agent "$a"
  done
elif [ -n "$requested_agents" ]; then
  old_ifs=$IFS
  IFS=','
  for raw in $requested_agents; do
    raw_trimmed=$(printf '%s' "$raw" | tr -d '[:space:]')
    if [ -z "$raw_trimmed" ]; then continue; fi
    norm=$(normalize_agent "$raw_trimmed")
    if [ -z "$norm" ]; then
      IFS=$old_ifs
      printf 'Error: unknown agent "%s". Run --list-agents to see valid names.\n' "$raw_trimmed" >&2
      exit 64
    fi
    append_unique_agent "$norm"
  done
  IFS=$old_ifs
else
  for a in $ALL_AGENTS; do
    if agent_detected "$a"; then
      append_unique_agent "$a"
    fi
  done
fi

core_canonical_dir=$(agent_target_dir "agents" "$scope" "$project_dir" "$CORE_SKILL")

print_memory_summary() {
  if [ "$total_mb" -gt 0 ] && [ "$avail_mb" -gt 0 ]; then
    printf 'RAM: %d MB free / %d MB total | profile=%s | jobs=%d | incremental=%s\n' \
      "$avail_mb" "$total_mb" "$mem_profile" "$jobs" \
      "$([ "$disable_incremental" -eq 1 ] && printf 'off' || printf 'default')"
  else
    printf 'RAM: unknown | profile=%s | jobs=%d | incremental=default\n' \
      "$mem_profile" "$jobs"
  fi
}

is_symlink_to() {
  link_path=$1
  expected_target=$2
  [ -L "$link_path" ] || return 1
  actual=$(readlink "$link_path" 2>/dev/null || printf '')
  [ -n "$actual" ] || return 1
  [ "$actual" = "$expected_target" ]
}

is_managed_dir() {
  dir_path=$1
  [ -d "$dir_path" ] && [ ! -L "$dir_path" ] && [ -f "$dir_path/$MANIFEST_NAME" ]
}

do_uninstall() {
  printf 'Uninstalling selected skills (%s scope)...\n' "$scope"
  removed=0
  for sname in $selected_skills; do
    canon=$(agent_target_dir "agents" "$scope" "$project_dir" "$sname")
    for a in $ALL_AGENTS; do
      if [ "$a" = "agents" ]; then continue; fi
      target=$(agent_target_dir "$a" "$scope" "$project_dir" "$sname")
      if is_symlink_to "$target" "$canon"; then
        if [ "$dry_run" -eq 1 ]; then
          printf '  [dry-run] would remove symlink: %s\n' "$target"
        else
          rm -f "$target"
          printf '  removed symlink: %s\n' "$target"
        fi
        removed=$((removed + 1))
      elif is_managed_dir "$target"; then
        if [ "$dry_run" -eq 1 ]; then
          printf '  [dry-run] would remove managed copy: %s\n' "$target"
        else
          rm -rf "$target"
          printf '  removed managed copy: %s\n' "$target"
        fi
        removed=$((removed + 1))
      fi
    done

    if is_managed_dir "$canon"; then
      if [ "$dry_run" -eq 1 ]; then
        printf '  [dry-run] would remove canonical dir: %s\n' "$canon"
      else
        rm -rf "$canon"
        printf '  removed canonical dir: %s\n' "$canon"
      fi
      removed=$((removed + 1))
    elif [ -e "$canon" ] || [ -L "$canon" ]; then
      printf '  skipped unmanaged path: %s (use --force to remove manually)\n' "$canon" >&2
    fi
  done

  if [ "$removed" -eq 0 ]; then
    printf 'Nothing managed to remove.\n'
  fi
}

if [ "$uninstall" -eq 1 ]; then
  do_uninstall
  exit 0
fi

if [ "$clean_cache" -eq 1 ]; then
  if ! skill_in_selection "$CORE_SKILL"; then
    printf 'Skipping cache cleanup: %s is not in selected skills.\n' "$CORE_SKILL" >&2
  else
    skill_target="$core_canonical_dir/tools/rust-guardrails/target"
    if [ -d "$skill_target" ] && [ ! -L "$skill_target" ]; then
      if [ "$dry_run" -eq 1 ]; then
        printf '[dry-run] would remove %s\n' "$skill_target"
      else
        rm -rf "$skill_target"
        printf 'Removed leftover build cache: %s\n' "$skill_target"
      fi
    else
      printf 'No leftover skill build cache found at %s\n' "$skill_target"
    fi
  fi
  if [ "$with_tool" -eq 0 ]; then
    exit 0
  fi
fi

print_memory_summary
printf 'Scope: %s | Mode: %s\n' \
  "$scope" "$([ "$use_copy" -eq 1 ] && printf 'copy' || printf 'symlink')"
printf 'Skills: %s\n' "$selected_skills"
printf 'Harnesses: %s\n' "$selected_agents"

if [ "$dry_run" -eq 1 ]; then
  printf 'Planned actions:\n'
  for sname in $selected_skills; do
    canon=$(agent_target_dir "agents" "$scope" "$project_dir" "$sname")
    printf '  [dry-run] install %s -> %s\n' "$sname" "$canon"
    for a in $selected_agents; do
      if [ "$a" = "agents" ]; then continue; fi
      target=$(agent_target_dir "$a" "$scope" "$project_dir" "$sname")
      if [ "$use_copy" -eq 1 ]; then
        printf '  [dry-run] copy -> %s\n' "$target"
      else
        printf '  [dry-run] symlink -> %s (target: %s)\n' "$target" "$canon"
      fi
    done
  done
  if [ "$with_tool" -eq 1 ] && skill_in_selection "$CORE_SKILL"; then
    printf '  [dry-run] build tools/rust-guardrails (--release --locked, jobs=%d) if cargo exists and RAM >= %d MB\n' \
      "$jobs" "$MIN_TOOL_AVAIL_MB"
  fi
  exit 0
fi

for sname in $selected_skills; do
  canon=$(agent_target_dir "agents" "$scope" "$project_dir" "$sname")
  if [ -e "$canon" ] || [ -L "$canon" ]; then
    if is_managed_dir "$canon"; then
      :
    elif [ "$force" -eq 1 ]; then
      printf 'Warning: overwriting existing unmanaged path %s (--force).\n' "$canon" >&2
    else
      printf 'Error: %s already exists and was not installed by this script.\n' "$canon" >&2
      printf 'Inspect local changes, then re-run with --force to replace it.\n' >&2
      exit 1
    fi
  fi
done

tmp_root=$(mktemp -d "${TMPDIR:-/tmp}/rust-rails.XXXXXX")
staging_src=""

if [ -n "$source_dir" ]; then
  if [ ! -f "$source_dir/SKILL.md" ]; then
    printf 'Error: --source directory does not contain SKILL.md: %s\n' "$source_dir" >&2
    exit 64
  fi
  staging_src=$(resolve_abs "$source_dir")
  printf 'Source: local directory (%s)\n' "$staging_src"
else
  tarball_url="https://github.com/$REPO_OWNER/$REPO_NAME/archive/$ref.tar.gz"
  archive_path="$tmp_root/skill.tar.gz"
  downloaded=0

  if command -v curl >/dev/null 2>&1 && command -v tar >/dev/null 2>&1; then
    printf 'Downloading %s ...\n' "$tarball_url"
    if curl -fsSL "$tarball_url" -o "$archive_path"; then
      downloaded=1
    fi
  elif command -v wget >/dev/null 2>&1 && command -v tar >/dev/null 2>&1; then
    printf 'Downloading %s ...\n' "$tarball_url"
    if wget -qO "$archive_path" "$tarball_url"; then
      downloaded=1
    fi
  fi

  if [ "$downloaded" -eq 1 ]; then
    extract_dir="$tmp_root/extract"
    mkdir -p "$extract_dir"
    tar -xzf "$archive_path" -C "$extract_dir"
    for d in "$extract_dir"/*; do
      if [ -d "$d" ] && [ -f "$d/SKILL.md" ]; then
        staging_src=$d
        break
      fi
    done
  elif command -v git >/dev/null 2>&1; then
    clone_dir="$tmp_root/repo"
    printf 'Falling back to shallow git clone (ref: %s)...\n' "$ref"
    if git clone --depth 1 --branch "$ref" "https://github.com/$REPO_OWNER/$REPO_NAME.git" "$clone_dir" 2>/dev/null; then
      staging_src=$clone_dir
    else
      git clone --depth 1 "https://github.com/$REPO_OWNER/$REPO_NAME.git" "$clone_dir"
      (cd "$clone_dir" && git checkout --quiet "$ref")
      staging_src=$clone_dir
    fi
  else
    printf 'Error: need curl/wget + tar (or git) to download the skill.\n' >&2
    exit 1
  fi

  if [ -z "$staging_src" ] || [ ! -f "$staging_src/SKILL.md" ]; then
    printf 'Error: downloaded archive did not contain SKILL.md.\n' >&2
    exit 1
  fi
fi

for sname in $selected_skills; do
  if [ "$sname" != "$CORE_SKILL" ]; then
    skill_check="$staging_src/skills/$sname/SKILL.md"
    if [ ! -f "$skill_check" ]; then
      printf 'Error: missing companion skill file: %s\n' "$skill_check" >&2
      exit 1
    fi
  fi
done

# Copy lightweight runtime payload for core skill (excludes .git, docs, examples, target, tests, baselines, skills).
copy_runtime_payload() {
  src=$1
  dst=$2
  mkdir -p "$dst"

  for f in SKILL.md engineering-guide.md LICENSE; do
    if [ -f "$src/$f" ]; then
      cp "$src/$f" "$dst/$f"
    fi
  done

  for dir in modes policies profiles references templates contracts scripts; do
    if [ -d "$src/$dir" ]; then
      cp -R "$src/$dir" "$dst/$dir"
    fi
  done

  src_tool="$src/tools/rust-guardrails"
  if [ -d "$src_tool" ]; then
    dst_tool="$dst/tools/rust-guardrails"
    mkdir -p "$dst_tool"
    for tf in Cargo.toml Cargo.lock rustfmt.toml; do
      if [ -f "$src_tool/$tf" ]; then
        cp "$src_tool/$tf" "$dst_tool/$tf"
      fi
    done
    if [ -d "$src_tool/src" ]; then
      cp -R "$src_tool/src" "$dst_tool/src"
    fi
  fi

  if [ -f "$dst/scripts/run-guardrails.sh" ]; then
    chmod +x "$dst/scripts/run-guardrails.sh"
  fi
  if [ -f "$dst/scripts/clean-cache.sh" ]; then
    chmod +x "$dst/scripts/clean-cache.sh"
  fi

  cat > "$dst/$MANIFEST_NAME" <<EOF
name=$CORE_SKILL
repo=$REPO_OWNER/$REPO_NAME
ref=$ref
scope=$scope
installed_at=$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || printf 'unknown')
memory_profile=$mem_profile
EOF
}

copy_companion_payload() {
  skill_src=$1
  dst=$2
  sname=$3
  license_src=${4:-}
  if [ ! -f "$skill_src/SKILL.md" ]; then
    printf 'Error: missing companion skill file: %s/SKILL.md\n' "$skill_src" >&2
    exit 1
  fi
  mkdir -p "$dst"
  cp -R "$skill_src"/. "$dst"/
  if [ -n "$license_src" ] && [ -f "$license_src" ]; then
    cp "$license_src" "$dst/LICENSE"
  fi
  cat > "$dst/$MANIFEST_NAME" <<EOF
name=$sname
repo=$REPO_OWNER/$REPO_NAME
ref=$ref
scope=$scope
installed_at=$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || printf 'unknown')
memory_profile=$mem_profile
EOF
}

installed_total_kb=0
for sname in $selected_skills; do
  canon=$(agent_target_dir "agents" "$scope" "$project_dir" "$sname")
  payload_dir="$tmp_root/payload-$sname"
  if [ "$sname" = "$CORE_SKILL" ]; then
    copy_runtime_payload "$staging_src" "$payload_dir"
  else
    copy_companion_payload "$staging_src/skills/$sname" "$payload_dir" "$sname" "$staging_src/LICENSE"
  fi

  canon_parent=$(dirname "$canon")
  mkdir -p "$canon_parent"
  rm -rf "$canon"
  mv "$payload_dir" "$canon"
  printf 'Installed canonical skill -> %s\n' "$canon"

  for a in $selected_agents; do
    if [ "$a" = "agents" ]; then continue; fi
    target=$(agent_target_dir "$a" "$scope" "$project_dir" "$sname")
    target_parent=$(dirname "$target")

    if [ -e "$target" ] || [ -L "$target" ]; then
      if is_symlink_to "$target" "$canon" || is_managed_dir "$target"; then
        rm -rf "$target"
      elif [ "$force" -eq 1 ]; then
        printf 'Warning: replacing unmanaged path %s (--force).\n' "$target" >&2
        rm -rf "$target"
      else
        printf 'Warning: skipping %s for %s (%s exists and is unmanaged; use --force to replace).\n' "$a" "$sname" "$target" >&2
        continue
      fi
    fi

    mkdir -p "$target_parent"
    if [ "$use_copy" -eq 1 ]; then
      cp -R "$canon" "$target"
      printf '  copied [%s] -> %s\n' "$a" "$target"
    else
      ln -s "$canon" "$target"
      printf '  linked [%s] -> %s\n' "$a" "$target"
    fi
  done

  sk=$(du -sk "$canon" 2>/dev/null | awk '{ print $1 }' || printf '0')
  case "$sk" in
    ''|*[!0-9]*) sk=0 ;;
  esac
  installed_total_kb=$((installed_total_kb + sk))
done

free_disk_mb() {
  d=$1
  if [ ! -d "$d" ]; then d="."; fi
  df -Pm "$d" 2>/dev/null | awk 'NR==2 { print $4 + 0 }' || printf '0'
}

if [ "$with_tool" -eq 1 ]; then
  if ! skill_in_selection "$CORE_SKILL"; then
    printf 'Skipping tool build: %s is not in selected skills.\n' "$CORE_SKILL" >&2
  else
    free_mb=$(free_disk_mb "$core_canonical_dir")
    if ! command -v cargo >/dev/null 2>&1; then
      printf 'Skipping tool build: cargo not found on PATH (skill instructions still work).\n' >&2
    elif [ "$force" -ne 1 ] && [ "$avail_mb" -gt 0 ] && [ "$avail_mb" -lt "$MIN_TOOL_AVAIL_MB" ]; then
      printf 'Skipping tool build: %d MB free RAM < %d MB threshold (re-run with --with-tool --force to override).\n' \
        "$avail_mb" "$MIN_TOOL_AVAIL_MB" >&2
    elif [ "$force" -ne 1 ] && [ "${free_mb:-0}" -gt 0 ] && [ "$free_mb" -lt "$MIN_FREE_DISK_MB" ]; then
      printf 'Skipping tool build: %d MB free disk < %d MB threshold (re-run with --with-tool --force to override).\n' \
        "$free_mb" "$MIN_FREE_DISK_MB" >&2
    else
      tool_dir="$core_canonical_dir/tools/rust-guardrails"
      manifest="$tool_dir/Cargo.toml"
      if [ -f "$manifest" ]; then
        printf 'Building rust-guardrails (--release --locked, jobs=%d, incremental=0)...\n' "$jobs"
        if command -v nice >/dev/null 2>&1; then
          CARGO_BUILD_JOBS="$jobs" CARGO_INCREMENTAL=0 \
            nice -n 10 cargo build --manifest-path "$manifest" --locked --release
        else
          CARGO_BUILD_JOBS="$jobs" CARGO_INCREMENTAL=0 \
            cargo build --manifest-path "$manifest" --locked --release
        fi
        mkdir -p "$core_canonical_dir/bin"
        cp "$tool_dir/target/release/rust-guardrails" "$core_canonical_dir/bin/rust-guardrails"
        chmod +x "$core_canonical_dir/bin/rust-guardrails"
        rm -rf "$tool_dir/target"
        printf 'Promoted binary to %s/bin/rust-guardrails and removed temporary target/ cache.\n' "$core_canonical_dir"
      fi
    fi
  fi
fi

printf 'Done. Disk footprint: ~%s KB across selected canonical skills + lightweight symlinks.\n' "$installed_total_kb"
if skill_in_selection "$CORE_SKILL"; then
  printf 'Run safely with: %s/scripts/run-guardrails.sh report <crate-dir> --format agent\n' "$core_canonical_dir"
fi
