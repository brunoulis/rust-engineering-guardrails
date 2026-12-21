//! Optional analyzers backed by external cargo tooling. Each one reports an
//! `AnalyzerRun` so the report states explicitly what was and was not checked.

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

pub mod bench;
pub mod clippy;
pub mod llvm_lines;
pub mod metadata;

/// Per-process resource caps applied to spawned Cargo commands without mutating global env.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CargoLimits {
    pub jobs: Option<usize>,
    pub disable_incremental: bool,
}

static DEFAULT_JOBS: AtomicUsize = AtomicUsize::new(0);
static DISABLE_INCREMENTAL: AtomicBool = AtomicBool::new(false);

pub fn set_cargo_limits(limits: CargoLimits) {
    DEFAULT_JOBS.store(limits.jobs.unwrap_or(0), Ordering::Relaxed);
    DISABLE_INCREMENTAL.store(limits.disable_incremental, Ordering::Relaxed);
}

fn current_limits() -> CargoLimits {
    let jobs = DEFAULT_JOBS.load(Ordering::Relaxed);
    CargoLimits { jobs: (jobs > 0).then_some(jobs), disable_incremental: DISABLE_INCREMENTAL.load(Ordering::Relaxed) }
}

/// The cargo binary: `$CARGO` when invoked through cargo, otherwise `cargo` on PATH.
pub fn cargo(root: &Path) -> Command {
    cargo_with_limits(root, current_limits())
}

/// Builds a Cargo `Command` in `root` with explicit child resource-limit env vars.
pub fn cargo_with_limits(root: &Path, limits: CargoLimits) -> Command {
    let bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut c = Command::new(bin);
    c.current_dir(root);
    if let Some(n) = limits.jobs {
        let val = n.to_string();
        c.env("CARGO_BUILD_JOBS", &val);
        c.env("RUST_TEST_THREADS", &val);
        c.env("NEXTEST_TEST_THREADS", &val);
    }
    if limits.disable_incremental {
        c.env("CARGO_INCREMENTAL", "0");
    }
    c
}

pub struct Timed {
    pub output: Output,
    pub secs: f64,
}

pub fn run_timed(mut c: Command) -> std::io::Result<Timed> {
    let start = Instant::now();
    let output = c.output()?;
    Ok(Timed { output, secs: start.elapsed().as_secs_f64() })
}

/// Makes a path reported by cargo relative to `root` with `/` separators. Returns `None`
/// for files outside the root (dependencies, std).
pub fn relativize(root: &Path, file: &str) -> Option<String> {
    let p = Path::new(file);
    // Existing files: canonical paths (resolves symlinks and Windows `\\?\` prefixes).
    if let (Ok(r), Ok(f)) = (root.canonicalize(), p.canonicalize()) {
        return f.strip_prefix(&r).ok().map(|rel| rel.to_string_lossy().replace('\\', "/"));
    }
    // Otherwise compare lexically normalized absolute paths.
    let cwd = std::env::current_dir().ok()?;
    let (r, f) = (normalize(&cwd.join(root)), normalize(&cwd.join(p)));
    f.strip_prefix(&r).ok().map(|rel| rel.to_string_lossy().replace('\\', "/"))
}

/// Removes `.` and resolves `..` without touching the file system.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

pub fn first_line(s: &str) -> String {
    s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn cargo_with_limits_sets_expected_child_env() {
        let c = cargo_with_limits(Path::new("."), CargoLimits { jobs: Some(2), disable_incremental: true });
        let envs: Vec<(&OsStr, Option<&OsStr>)> = c.get_envs().collect();
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("CARGO_BUILD_JOBS")).and_then(|(_, v)| *v), Some(OsStr::new("2")));
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("RUST_TEST_THREADS")).and_then(|(_, v)| *v), Some(OsStr::new("2")));
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("NEXTEST_TEST_THREADS")).and_then(|(_, v)| *v), Some(OsStr::new("2")));
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("CARGO_INCREMENTAL")).and_then(|(_, v)| *v), Some(OsStr::new("0")));
    }

    #[test]
    fn cargo_with_default_limits_adds_no_override_env() {
        let c = cargo_with_limits(Path::new("."), CargoLimits::default());
        let envs: Vec<(&OsStr, Option<&OsStr>)> = c.get_envs().collect();
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("CARGO_BUILD_JOBS")), None);
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("RUST_TEST_THREADS")), None);
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("NEXTEST_TEST_THREADS")), None);
        assert_eq!(envs.iter().find(|(k, _)| *k == OsStr::new("CARGO_INCREMENTAL")), None);
    }
}
