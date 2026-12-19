#!/bin/sh
set -eu

# RAM-safe wrapper for rust-guardrails.
# All wrapper notices go to stderr so stdout stays clean for JSON/SARIF/agent output.

MIN_LAZY_BUILD_MB=1024
MIN_BUILD_CMD_MB=768
MIN_STATIC_CMD_MB=256
MIN_FREE_DISK_MB=1024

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
skill_bin="$skill_dir/bin/rust-guardrails"
tool_dir="$skill_dir/tools/rust-guardrails"
manifest="$tool_dir/Cargo.toml"

# Convenient passthrough: `run-guardrails.sh clean-cache ...`
if [ "${1:-}" = "clean-cache" ]; then
  shift
  exec "$script_dir/clean-cache.sh" "$@"
fi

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
    low_memory=0
    return
  fi

  if [ "$avail_mb" -lt 2048 ] || [ "$total_mb" -le 8192 ]; then
    mem_profile="low"
    jobs=1
    disable_incremental=1
    low_memory=1
  elif [ "$avail_mb" -lt 6144 ]; then
    mem_profile="medium"
    jobs=2
    disable_incremental=0
    low_memory=0
  else
    mem_profile="high"
    jobs=4
    disable_incremental=0
    low_memory=0
  fi
}

detect_memory
compute_profile

if [ -n "${RUST_RAILS_JOBS:-}" ]; then
  case "$RUST_RAILS_JOBS" in
    ''|*[!0-9]*)
      printf 'Error: RUST_RAILS_JOBS must be a positive integer.\n' >&2
      exit 64
      ;;
  esac
  if [ "$RUST_RAILS_JOBS" -lt 1 ]; then
    printf 'Error: RUST_RAILS_JOBS must be >= 1.\n' >&2
    exit 64
  fi
  jobs=$RUST_RAILS_JOBS
fi

if [ "${RUST_RAILS_PRINT_MEMORY:-0}" = "1" ]; then
  printf 'total_mb=%d avail_mb=%d profile=%s jobs=%d disable_incremental=%d low_memory=%d\n' \
    "$total_mb" "$avail_mb" "$mem_profile" "$jobs" "$disable_incremental" "$low_memory" >&2
  exit 0
fi

# Classify invocation without consuming caller arguments.
cmd=${1:-help}
is_meta=0
has_jobs_flag=0
has_low_mem_flag=0
has_with_or_deep=0
skip_list=""
prev_is_skip=0

for arg in "$@"; do
  if [ "$prev_is_skip" -eq 1 ]; then
    skip_list="${skip_list:+$skip_list,}$arg"
    prev_is_skip=0
    continue
  fi
  case "$arg" in
    --help|-h|help|--version|-V|version) is_meta=1 ;;
    --jobs|--jobs=*) has_jobs_flag=1 ;;
    --low-memory) has_low_mem_flag=1 ;;
    --with|--deep) has_with_or_deep=1 ;;
    --skip) prev_is_skip=1 ;;
    --skip=*) skip_list="${skip_list:+$skip_list,}${arg#--skip=}" ;;
  esac
done

skip_has() {
  needle=$1
  case ",$skip_list," in
    *",$needle,"*) return 0 ;;
    *) return 1 ;;
  esac
}

is_build_backed=0
if [ "$cmd" = "gate" ]; then
  if ! (skip_has clippy && skip_has test); then
    is_build_backed=1
  fi
elif [ "$cmd" = "report" ] && [ "$has_with_or_deep" -eq 1 ]; then
  is_build_backed=1
fi

# Locate existing binary (prefer promoted cache-free binary in <skill>/bin).
bin_path=""
if [ -x "$skill_bin" ]; then
  bin_path="$skill_bin"
elif [ -x "$tool_dir/target/release/rust-guardrails" ]; then
  bin_path="$tool_dir/target/release/rust-guardrails"
elif [ -x "$tool_dir/target/debug/rust-guardrails" ]; then
  bin_path="$tool_dir/target/debug/rust-guardrails"
elif command -v rust-guardrails >/dev/null 2>&1; then
  bin_path=$(command -v rust-guardrails)
fi

check_min_ram() {
  min_mb=$1
  label=$2
  if [ "${RUST_RAILS_FORCE_MEM:-0}" = "1" ]; then
    return 0
  fi
  if [ "$avail_mb" -gt 0 ] && [ "$avail_mb" -lt "$min_mb" ]; then
    printf 'Error: only %d MB RAM available (minimum %d MB for %s).\n' \
      "$avail_mb" "$min_mb" "$label" >&2
    printf 'Free memory and retry, skip build-backed checks, or set RUST_RAILS_FORCE_MEM=1 to override.\n' >&2
    exit 75
  fi
}

free_disk_mb() {
  d=$1
  if [ ! -d "$d" ]; then d="."; fi
  df -Pm "$d" 2>/dev/null | awk 'NR==2 { print $4 + 0 }' || printf '0'
}

check_min_disk() {
  target_dir=$1
  label=$2
  if [ "${RUST_RAILS_FORCE_DISK:-0}" = "1" ]; then
    return 0
  fi
  disk_mb=$(free_disk_mb "$target_dir")
  if [ "${disk_mb:-0}" -gt 0 ] && [ "$disk_mb" -lt "$MIN_FREE_DISK_MB" ]; then
    printf 'Error: only %d MB free disk space (minimum %d MB for %s).\n' \
      "$disk_mb" "$MIN_FREE_DISK_MB" "$label" >&2
    printf 'Clean Cargo build caches with: %s/clean-cache.sh %s --all\n' \
      "$script_dir" "$target_dir" >&2
    printf 'Or set RUST_RAILS_FORCE_DISK=1 to override.\n' >&2
    exit 75
  fi
}

# Lazy release build if no binary is available (promotes binary and removes target/).
if [ -z "$bin_path" ]; then
  if [ ! -f "$manifest" ]; then
    printf 'Error: rust-guardrails binary not found and Cargo.toml missing at %s.\n' "$manifest" >&2
    exit 127
  fi
  if ! command -v cargo >/dev/null 2>&1; then
    printf 'Error: rust-guardrails binary not found and cargo is not on PATH.\n' >&2
    printf 'Install Rust (1.96+) or inspect code using the skill references manually.\n' >&2
    exit 127
  fi
  check_min_ram "$MIN_LAZY_BUILD_MB" "building rust-guardrails"
  check_min_disk "$skill_dir" "building rust-guardrails"
  printf '[rust-rails] Building rust-guardrails (--release --locked, jobs=%d, incremental=0)...\n' "$jobs" >&2
  if command -v nice >/dev/null 2>&1; then
    CARGO_BUILD_JOBS="$jobs" CARGO_INCREMENTAL=0 \
      nice -n 10 cargo build --manifest-path "$manifest" --locked --release >&2
  else
    CARGO_BUILD_JOBS="$jobs" CARGO_INCREMENTAL=0 \
      cargo build --manifest-path "$manifest" --locked --release >&2
  fi
  mkdir -p "$skill_dir/bin"
  cp "$tool_dir/target/release/rust-guardrails" "$skill_bin"
  chmod +x "$skill_bin"
  rm -rf "$tool_dir/target"
  printf '[rust-rails] Promoted binary to %s and cleaned temporary Cargo target/ cache.\n' "$skill_bin" >&2
  bin_path="$skill_bin"
fi

# Guard against critically low RAM/disk before running the binary.
if [ "$is_meta" -eq 0 ]; then
  if [ "$is_build_backed" -eq 1 ]; then
    check_min_ram "$MIN_BUILD_CMD_MB" "build-backed $cmd"
    check_min_disk "." "build-backed $cmd"
  else
    check_min_ram "$MIN_STATIC_CMD_MB" "static $cmd"
  fi
fi

if [ "$total_mb" -gt 0 ] && [ "$avail_mb" -gt 0 ]; then
  printf '[rust-rails] RAM: %d MB free / %d MB total | profile=%s | jobs=%d | incremental=%s\n' \
    "$avail_mb" "$total_mb" "$mem_profile" "$jobs" \
    "$([ "$disable_incremental" -eq 1 ] && printf 'off' || printf 'default')" >&2
else
  printf '[rust-rails] RAM: unknown | profile=%s | jobs=%d | incremental=default\n' \
    "$mem_profile" "$jobs" >&2
fi

# Export conservative Cargo/test caps when caller has not already set them.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$jobs}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$jobs}"
if [ "$disable_incremental" -eq 1 ] && [ -z "${CARGO_INCREMENTAL:-}" ]; then
  export CARGO_INCREMENTAL=0
fi

# Inject --low-memory or --jobs for report/gate without overriding explicit flags.
if [ "$is_meta" -eq 0 ] && { [ "$cmd" = "report" ] || [ "$cmd" = "gate" ]; }; then
  if [ "$has_jobs_flag" -eq 0 ] && [ "$has_low_mem_flag" -eq 0 ]; then
    if [ "$low_memory" -eq 1 ]; then
      printf '[rust-rails] Low-memory profile: adding --low-memory (jobs=1, incremental=0).\n' >&2
      set -- "$@" --low-memory
    else
      set -- "$@" --jobs "$jobs"
    fi
  fi
fi

if command -v nice >/dev/null 2>&1; then
  exec nice -n 10 "$bin_path" "$@"
fi
exec "$bin_path" "$@"
