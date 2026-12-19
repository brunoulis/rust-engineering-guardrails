#!/bin/sh
set -eu

# Safe Cargo compilation-cache cleaner for rust-engineering-guardrails.
#
# By default, trims only target/*/incremental, target/doc, and the skill's own
# leftover tools/rust-guardrails/target/ cache (preserving compiled binaries).
# With --all, removes entire Cargo target/ directories under ROOT (only when a
# sibling Cargo.toml exists). Never follows symlinks or touches sources/.git.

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

usage() {
  cat <<'EOF'
Clean Cargo compilation caches safely to avoid filling disks.

Usage:
  clean-cache.sh [ROOT] [options]

Options:
  --all                 Remove entire Cargo target/ directories under ROOT
                        (only where a sibling Cargo.toml exists), plus the
                        skill's own tools/rust-guardrails/target/.
  --if-over-mb <MB>     Only delete if total discovered cache size >= <MB>.
  --skill-only          Clean only the skill's tools/rust-guardrails/target/.
  --dry-run             List matching paths and reclaimable MB without deleting.
  -h, --help            Show this help

Default mode (without --all):
  Removes target/*/incremental, target/doc, and tools/rust-guardrails/target/.
  Compiled binaries in target/release/ and target/debug/ are preserved.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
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

case "$if_over_mb" in
  ''|*[!0-9]*)
    printf 'Error: --if-over-mb must be a non-negative integer.\n' >&2
    exit 64
    ;;
esac

if [ "$skill_only" -eq 0 ]; then
  if [ ! -d "$root" ]; then
    printf 'Error: root directory does not exist: %s\n' "$root" >&2
    exit 64
  fi
  root=$(resolve_dir "$root")
fi

dir_size_kb() {
  d=$1
  du -sk "$d" 2>/dev/null | awk '{ print $1 + 0 }' || printf '0'
}

free_disk_mb() {
  d=$1
  df -Pm "$d" 2>/dev/null | awk 'NR==2 { print $4 + 0 }' || printf '0'
}

tmp_list=$(mktemp "${TMPDIR:-/tmp}/rust-rails-clean.XXXXXX")
trap 'rm -f "$tmp_list"' EXIT INT TERM HUP

add_candidate() {
  cand=$1
  if [ ! -d "$cand" ] || [ -L "$cand" ]; then
    return
  fi
  # Deduplicate exact paths.
  if grep -Fqx "$cand" "$tmp_list" 2>/dev/null; then
    return
  fi
  printf '%s\n' "$cand" >> "$tmp_list"
}

# Always include the skill's own leftover build cache if present.
if [ -d "$skill_target" ] && [ ! -L "$skill_target" ]; then
  add_candidate "$skill_target"
fi

# Discover Cargo target/ directories under ROOT without following symlinks.
if [ "$skill_only" -eq 0 ]; then
  find_targets=$(mktemp "${TMPDIR:-/tmp}/rust-rails-targets.XXXXXX")
  trap 'rm -f "$tmp_list" "$find_targets"' EXIT INT TERM HUP

  find "$root" \
    \( -name .git -o -name node_modules -o -name .dart_tool \) -prune -o \
    -type d -name target -print -prune > "$find_targets" 2>/dev/null || true

  while IFS= read -r tdir; do
    [ -n "$tdir" ] || continue
    parent=$(dirname "$tdir")
    # Safety: only clean target/ directories that belong to a Cargo project.
    if [ ! -f "$parent/Cargo.toml" ]; then
      continue
    fi
    if [ "$clean_all" -eq 1 ]; then
      add_candidate "$tdir"
    else
      if [ -d "$tdir/doc" ] && [ ! -L "$tdir/doc" ]; then
        add_candidate "$tdir/doc"
      fi
      for inc in "$tdir"/*/incremental; do
        if [ -d "$inc" ] && [ ! -L "$inc" ]; then
          add_candidate "$inc"
        fi
      done
    fi
  done < "$find_targets"
fi

total_kb=0
count=0
while IFS= read -r cand; do
  [ -n "$cand" ] || continue
  kb=$(dir_size_kb "$cand")
  total_kb=$((total_kb + kb))
  count=$((count + 1))
done < "$tmp_list"

total_mb=$((total_kb / 1024))
if [ "$count" -eq 0 ]; then
  printf 'No Cargo compilation caches found.\n'
  exit 0
fi

if [ "$if_over_mb" -gt 0 ] && [ "$total_mb" -lt "$if_over_mb" ]; then
  printf 'Found %d cache path(s) totaling %d MB (< threshold %d MB); nothing removed.\n' \
    "$count" "$total_mb" "$if_over_mb"
  exit 0
fi

mode_label="incremental/doc + skill cache"
if [ "$skill_only" -eq 1 ]; then
  mode_label="skill cache only"
elif [ "$clean_all" -eq 1 ]; then
  mode_label="all Cargo target/ + skill cache"
fi

printf 'Cache cleanup (%s): %d path(s), ~%d MB\n' "$mode_label" "$count" "$total_mb"

reclaimed_kb=0
while IFS= read -r cand; do
  [ -n "$cand" ] || continue
  kb=$(dir_size_kb "$cand")
  mb=$((kb / 1024))
  if [ "$dry_run" -eq 1 ]; then
    printf '  [dry-run] would remove (%d MB): %s\n' "$mb" "$cand"
  else
    rm -rf "$cand"
    printf '  removed (%d MB): %s\n' "$mb" "$cand"
    reclaimed_kb=$((reclaimed_kb + kb))
  fi
done < "$tmp_list"

if [ "$dry_run" -eq 1 ]; then
  printf 'Dry-run complete. Reclaimable: ~%d MB.\n' "$total_mb"
else
  check_dir="$skill_dir"
  if [ "$skill_only" -eq 0 ]; then check_dir="$root"; fi
  free_mb=$(free_disk_mb "$check_dir")
  printf 'Done. Reclaimed: ~%d MB | Free disk: %d MB.\n' "$((reclaimed_kb / 1024))" "$free_mb"
fi
