#!/bin/sh
set -eu

# Safe lifecycle-aware Cargo compilation-cache cleaner for rust-engineering-guardrails.
#
# Modes:
#   default               Trim target/*/incremental, target/doc, and skill target/.
#   --all                 Remove entire Cargo target/ directories under ROOT.
#   --older-than-days N   Inactive target/ -> remove wholly; active target/ -> prune
#                         stale items in deps/, build/, incremental/, doc/, flycheck*,
#                         and rust-analyzer older than N days.
#   --budget-gb G         LRU-evict oldest Cargo target/ directories until total <= G GB.
#   --budget-mb M         Same as --budget-gb in MB (useful for fine-grained limits/tests).
#   --sweep               Preset: --older-than-days 14 --budget-gb 25.
#   --include-cargo-cache Also clean regenerable $CARGO_HOME/registry/src and git/checkouts.
#
# Safety: never follows symlinks, only removes target/ beside a Cargo.toml
# (except the skill's own tools/rust-guardrails/target/), and never touches
# .git, sources, Cargo.toml, Cargo.lock, .rust-guardrails, or $CARGO_HOME/{bin,credentials*,config.toml}.

resolve_dir() {
  target=$1
  (cd "$target" 2>/dev/null && pwd -P)
}

script_path=$0
case "$script_path" in
  */*) script_dir=$(resolve_dir "${script_path%/*}") ;;
  *) script_dir=$(resolve_dir ".") ;;
esac
skill_dir=$(resolve_dir "$script_dir/..")
skill_target="$skill_dir/tools/rust-guardrails/target"

root="."
clean_all=0
skill_only=0
dry_run=0
if_over_mb=0
older_than_days=""
budget_mb=0
include_cargo_cache=0
sweep=0

usage() {
  cat <<'EOF'
Clean Cargo compilation caches safely with lifecycle retention and LRU budgets.

Usage:
  clean-cache.sh [ROOT] [options]

Options:
  --sweep               Preset: --older-than-days 14 --budget-gb 25
  --older-than-days <N> Inactive Cargo target/ (>= N days old): remove entirely.
                        Active Cargo target/: prune stale entries in deps/, build/,
                        incremental/, doc/, flycheck*, and rust-analyzer.
  --budget-gb <GB>      After pruning, LRU-evict oldest Cargo target/ directories
                        until remaining total <= <GB> GB.
  --budget-mb <MB>      Same as --budget-gb, in MB.
  --include-cargo-cache Also clean $CARGO_HOME/registry/src and git/checkouts
                        (respects --older-than-days; never touches bin or credentials).
  --all                 Remove entire Cargo target/ directories under ROOT
                        (only where a sibling Cargo.toml exists), plus the
                        skill's own tools/rust-guardrails/target/.
  --if-over-mb <MB>     Only delete if total discovered cache size >= <MB>.
  --skill-only          Clean only the skill's tools/rust-guardrails/target/.
  --dry-run             Show planned removals, LRU evictions, and MB without deleting.
  -h, --help            Show this help

Default mode (without --all, --sweep, --older-than-days, or --budget-*):
  Removes target/*/incremental, target/doc, and tools/rust-guardrails/target/.
  Compiled binaries in target/release/ and target/debug/ are preserved.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --sweep)
      sweep=1
      shift
      ;;
    --all)
      clean_all=1
      shift
      ;;
    --skill-only)
      skill_only=1
      shift
      ;;
    --dry-run)
      dry_run=1
      shift
      ;;
    --include-cargo-cache)
      include_cargo_cache=1
      shift
      ;;
    --if-over-mb)
      if [ $# -lt 2 ]; then
        printf 'Error: --if-over-mb requires a value.\n' >&2
        exit 64
      fi
      if_over_mb=$2
      shift 2
      ;;
    --if-over-mb=*)
      if_over_mb=${1#--if-over-mb=}
      shift
      ;;
    --older-than-days)
      if [ $# -lt 2 ]; then
        printf 'Error: --older-than-days requires a value.\n' >&2
        exit 64
      fi
      older_than_days=$2
      shift 2
      ;;
    --older-than-days=*)
      older_than_days=${1#--older-than-days=}
      shift
      ;;
    --budget-gb)
      if [ $# -lt 2 ]; then
        printf 'Error: --budget-gb requires a value.\n' >&2
        exit 64
      fi
      case "$2" in
        ''|*[!0-9]*)
          printf 'Error: --budget-gb must be a positive integer.\n' >&2
          exit 64
          ;;
      esac
      if [ "$2" -lt 1 ]; then
        printf 'Error: --budget-gb must be >= 1.\n' >&2
        exit 64
      fi
      budget_mb=$(($2 * 1024))
      shift 2
      ;;
    --budget-gb=*)
      val=${1#--budget-gb=}
      case "$val" in
        ''|*[!0-9]*)
          printf 'Error: --budget-gb must be a positive integer.\n' >&2
          exit 64
          ;;
      esac
      if [ "$val" -lt 1 ]; then
        printf 'Error: --budget-gb must be >= 1.\n' >&2
        exit 64
      fi
      budget_mb=$((val * 1024))
      shift
      ;;
    --budget-mb)
      if [ $# -lt 2 ]; then
        printf 'Error: --budget-mb requires a value.\n' >&2
        exit 64
      fi
      case "$2" in
        ''|*[!0-9]*)
          printf 'Error: --budget-mb must be a positive integer.\n' >&2
          exit 64
          ;;
      esac
      if [ "$2" -lt 1 ]; then
        printf 'Error: --budget-mb must be >= 1.\n' >&2
        exit 64
      fi
      budget_mb=$2
      shift 2
      ;;
    --budget-mb=*)
      val=${1#--budget-mb=}
      case "$val" in
        ''|*[!0-9]*)
          printf 'Error: --budget-mb must be a positive integer.\n' >&2
          exit 64
          ;;
      esac
      if [ "$val" -lt 1 ]; then
        printf 'Error: --budget-mb must be >= 1.\n' >&2
        exit 64
      fi
      budget_mb=$val
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    -*)
      printf 'Error: unknown option: %s\n' "$1" >&2
      usage >&2
      exit 64
      ;;
    *)
      root=$1
      shift
      ;;
  esac
done

if [ "$sweep" -eq 1 ]; then
  if [ -z "$older_than_days" ]; then older_than_days=14; fi
  if [ "$budget_mb" -eq 0 ]; then budget_mb=$((25 * 1024)); fi
fi

case "$if_over_mb" in
  ''|*[!0-9]*)
    printf 'Error: --if-over-mb must be a non-negative integer.\n' >&2
    exit 64
    ;;
esac

if [ -n "$older_than_days" ]; then
  case "$older_than_days" in
    ''|*[!0-9]*)
      printf 'Error: --older-than-days must be a non-negative integer.\n' >&2
      exit 64
      ;;
  esac
fi

if [ "$skill_only" -eq 0 ]; then
  if [ ! -d "$root" ]; then
    printf 'Error: root directory does not exist: %s\n' "$root" >&2
    exit 64
  fi
  root=$(resolve_dir "$root")
fi

# Portable mtime in Unix epoch seconds (BSD/macOS stat -f, GNU/Linux stat -c).
mtime_epoch() {
  p=$1
  if stat -f %m "$p" >/dev/null 2>&1; then
    stat -f %m "$p"
  else
    stat -c %Y "$p" 2>/dev/null || printf '0'
  fi
}

# Latest mtime across a directory (up to depth 3) without following symlinks.
latest_mtime() {
  d=$1
  max_t=$(mtime_epoch "$d")
  find_m=$(mktemp "${TMPDIR:-/tmp}/rust-rails-mt.XXXXXX")
  find "$d" -maxdepth 3 ! -type l -print > "$find_m" 2>/dev/null || true
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    t=$(mtime_epoch "$entry")
    if [ "${t:-0}" -gt "${max_t:-0}" ] 2>/dev/null; then
      max_t=$t
    fi
  done < "$find_m"
  rm -f "$find_m"
  printf '%s' "$max_t"
}

entry_size_kb() {
  p=$1
  du -sk "$p" 2>/dev/null | awk '{ print $1 + 0 }' || printf '0'
}

free_disk_mb() {
  d=$1
  df -Pm "$d" 2>/dev/null | awk 'NR==2 { print $4 + 0 }' || printf '0'
}

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/rust-rails-clean.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT INT TERM HUP

tmp_actions="$tmp_dir/actions.tsv"
tmp_full_targets="$tmp_dir/full_targets.txt"
tmp_targets="$tmp_dir/targets.txt"
tmp_lru="$tmp_dir/lru.tsv"
: > "$tmp_actions"
: > "$tmp_full_targets"
: > "$tmp_targets"
: > "$tmp_lru"

seen_action() {
  cand=$1
  awk -F '\t' -v p="$cand" '$3 == p { found=1; exit } END { exit !found }' "$tmp_actions"
}

is_under_full_target() {
  cand=$1
  awk -v p="$cand" '{
    if (p == $0 || index(p, $0 "/") == 1) { found=1; exit }
  } END { exit !found }' "$tmp_full_targets"
}

add_action() {
  reason=$1
  cand=$2
  if [ ! -e "$cand" ] || [ -L "$cand" ]; then
    return
  fi
  if is_under_full_target "$cand"; then
    return
  fi
  if seen_action "$cand"; then
    return
  fi
  kb=$(entry_size_kb "$cand")
  printf '%s\t%s\t%s\n' "$reason" "$kb" "$cand" >> "$tmp_actions"
  if [ "$reason" = "full-target" ] || [ "$reason" = "inactive-target" ] || [ "$reason" = "lru-evict" ]; then
    printf '%s\n' "$cand" >> "$tmp_full_targets"
  fi
}

cutoff_epoch=0
if [ -n "$older_than_days" ]; then
  now_epoch=$(date +%s)
  cutoff_epoch=$((now_epoch - older_than_days * 86400))
fi

# Always include the skill's own leftover build cache if present.
if [ -d "$skill_target" ] && [ ! -L "$skill_target" ]; then
  add_action "skill-cache" "$skill_target"
fi

# Discover Cargo target/ directories under ROOT without following symlinks.
if [ "$skill_only" -eq 0 ]; then
  raw_targets="$tmp_dir/raw_targets.txt"
  find "$root" \
    \( -name .git -o -name node_modules -o -name .dart_tool \) -prune -o \
    -type d -name target -print -prune > "$raw_targets" 2>/dev/null || true

  while IFS= read -r tdir; do
    [ -n "$tdir" ] || continue
    parent=$(dirname "$tdir")
    # Safety: only touch target/ directories belonging to a Cargo project.
    if [ ! -f "$parent/Cargo.toml" ]; then
      continue
    fi
    printf '%s\n' "$tdir" >> "$tmp_targets"
  done < "$raw_targets"
fi

# Pass 1: explicit --all, age-based retention, or default incremental/doc trim.
while IFS= read -r tdir; do
  [ -n "$tdir" ] || continue
  if [ "$clean_all" -eq 1 ]; then
    add_action "full-target" "$tdir"
  elif [ -n "$older_than_days" ]; then
    lm=$(latest_mtime "$tdir")
    if [ "$lm" -lt "$cutoff_epoch" ]; then
      add_action "inactive-target" "$tdir"
    else
      # Active project: keep warm cache, prune stale artifacts only.
      if [ -d "$tdir/doc" ] && [ ! -L "$tdir/doc" ]; then
        if [ "$(latest_mtime "$tdir/doc")" -lt "$cutoff_epoch" ]; then
          add_action "stale-doc" "$tdir/doc"
        fi
      fi
      for extra in "$tdir"/flycheck* "$tdir/rust-analyzer"; do
        if [ -d "$extra" ] && [ ! -L "$extra" ]; then
          if [ "$(latest_mtime "$extra")" -lt "$cutoff_epoch" ]; then
            add_action "stale-ide-cache" "$extra"
          fi
        fi
      done
      for prof in "$tdir"/*; do
        [ -d "$prof" ] && [ ! -L "$prof" ] || continue
        for sub in deps build incremental; do
          sub_dir="$prof/$sub"
          [ -d "$sub_dir" ] && [ ! -L "$sub_dir" ] || continue
          for item in "$sub_dir"/*; do
            [ -e "$item" ] && [ ! -L "$item" ] || continue
            im=$(mtime_epoch "$item")
            if [ "$im" -lt "$cutoff_epoch" ]; then
              add_action "stale-$sub" "$item"
            fi
          done
        done
      done
    fi
  elif [ "$budget_mb" -eq 0 ]; then
    # Default safe trim: incremental and doc only (keep compiled binaries).
    if [ -d "$tdir/doc" ] && [ ! -L "$tdir/doc" ]; then
      add_action "doc" "$tdir/doc"
    fi
    for inc in "$tdir"/*/incremental; do
      if [ -d "$inc" ] && [ ! -L "$inc" ]; then
        add_action "incremental" "$inc"
      fi
    done
  fi
done < "$tmp_targets"

# Pass 2: optional LRU budget across remaining Cargo target/ directories.
if [ "$skill_only" -eq 0 ] && [ "$clean_all" -eq 0 ] && [ "$budget_mb" -gt 0 ]; then
  budget_kb=$((budget_mb * 1024))
  remaining_total_kb=0
  unsorted_lru="$tmp_dir/lru_unsorted.tsv"
  : > "$unsorted_lru"

  while IFS= read -r tdir; do
    [ -n "$tdir" ] || continue
    if is_under_full_target "$tdir"; then
      continue
    fi
    full_kb=$(entry_size_kb "$tdir")
    # Subtract KB of sub-items already queued for removal under this target/.
    pruned_kb=$(awk -F '\t' -v prefix="$tdir/" '
      index($3, prefix) == 1 { s += $2 }
      END { print s + 0 }
    ' "$tmp_actions")
    rem_kb=$((full_kb - pruned_kb))
    if [ "$rem_kb" -lt 0 ]; then rem_kb=0; fi
    lm=$(latest_mtime "$tdir")
    printf '%s\t%s\t%s\n' "$lm" "$rem_kb" "$tdir" >> "$unsorted_lru"
    remaining_total_kb=$((remaining_total_kb + rem_kb))
  done < "$tmp_targets"

  if [ "$remaining_total_kb" -gt "$budget_kb" ]; then
    sort -n -k1,1 "$unsorted_lru" > "$tmp_lru"
    while IFS="$(printf '\t')" read -r lm rem_kb tdir; do
      [ -n "$tdir" ] || continue
      if [ "$remaining_total_kb" -le "$budget_kb" ]; then
        break
      fi
      # Drop earlier child actions under tdir so we don't double-count sizes.
      awk -F '\t' -v prefix="$tdir/" 'index($3, prefix) != 1 { print }' "$tmp_actions" > "$tmp_dir/actions.next"
      mv "$tmp_dir/actions.next" "$tmp_actions"
      add_action "lru-evict" "$tdir"
      remaining_total_kb=$((remaining_total_kb - rem_kb))
    done < "$tmp_lru"
  fi
fi

# Pass 3: optional global Cargo cache cleanup (never touches bin, credentials*, config.toml).
if [ "$include_cargo_cache" -eq 1 ]; then
  cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  for base in "$cargo_home/registry/src" "$cargo_home/git/checkouts"; do
    [ -d "$base" ] && [ ! -L "$base" ] || continue
    if [ -n "$older_than_days" ]; then
      for bucket in "$base"/*; do
        [ -d "$bucket" ] && [ ! -L "$bucket" ] || continue
        for entry in "$bucket"/*; do
          [ -d "$entry" ] && [ ! -L "$entry" ] || continue
          if [ "$(latest_mtime "$entry")" -lt "$cutoff_epoch" ]; then
            add_action "cargo-cache-stale" "$entry"
          fi
        done
      done
    else
      add_action "cargo-cache" "$base"
    fi
  done
fi

total_kb=$(awk -F '\t' '{ s += $2 } END { print s + 0 }' "$tmp_actions")
count=$(awk 'END { print NR + 0 }' "$tmp_actions")
total_mb=$((total_kb / 1024))

if [ "$count" -eq 0 ]; then
  printf 'No matching Cargo compilation caches to clean.\n'
  exit 0
fi

if [ "$if_over_mb" -gt 0 ] && [ "$total_mb" -lt "$if_over_mb" ]; then
  printf 'Found %d cache item(s) totaling %d MB (< threshold %d MB); nothing removed.\n' \
    "$count" "$total_mb" "$if_over_mb"
  exit 0
fi

if [ "$sweep" -eq 1 ]; then
  mode_label="sweep (older-than=${older_than_days}d, budget=${budget_mb}MB)"
elif [ "$skill_only" -eq 1 ]; then
  mode_label="skill cache only"
elif [ "$clean_all" -eq 1 ]; then
  mode_label="all Cargo target/ + skill cache"
elif [ -n "$older_than_days" ] && [ "$budget_mb" -gt 0 ]; then
  mode_label="older-than=${older_than_days}d + LRU budget=${budget_mb}MB"
elif [ -n "$older_than_days" ]; then
  mode_label="older-than=${older_than_days}d"
elif [ "$budget_mb" -gt 0 ]; then
  mode_label="LRU budget=${budget_mb}MB"
else
  mode_label="incremental/doc + skill cache"
fi

printf 'Cache cleanup (%s): %d item(s), ~%d MB\n' "$mode_label" "$count" "$total_mb"

reclaimed_kb=0
while IFS="$(printf '\t')" read -r reason kb cand; do
  [ -n "$cand" ] || continue
  mb=$((kb / 1024))
  if [ "$dry_run" -eq 1 ]; then
    printf '  [dry-run] [%s] would remove (%d MB): %s\n' "$reason" "$mb" "$cand"
  else
    rm -rf "$cand"
    printf '  [%s] removed (%d MB): %s\n' "$reason" "$mb" "$cand"
    reclaimed_kb=$((reclaimed_kb + kb))
  fi
done < "$tmp_actions"

if [ "$dry_run" -eq 1 ]; then
  printf 'Dry-run complete. Reclaimable: ~%d MB.\n' "$total_mb"
else
  check_dir="$skill_dir"
  if [ "$skill_only" -eq 0 ]; then check_dir="$root"; fi
  free_mb=$(free_disk_mb "$check_dir")
  printf 'Done. Reclaimed: ~%d MB | Free disk: %d MB.\n' "$((reclaimed_kb / 1024))" "$free_mb"
fi
