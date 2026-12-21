//! Integration tests for `--format pr`, `watch --once`, and `gate --runner nextest`.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let p = Self(std::env::temp_dir().join(format!("rust-guardrails-pwn-{label}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))));
        let _ = std::fs::remove_dir_all(&p.0);
        std::fs::create_dir_all(&p.0).unwrap();
        p
    }
    fn write(&self, rel: &str, contents: &str) {
        let full = self.0.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, contents).unwrap();
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(args).output().expect("binary runs")
}

#[test]
fn report_pr_format_renders_markdown_summary() {
    let dir = TempDir::new("report-pr");
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn boom(v: Option<u8>) -> u8 { v.unwrap() }\n");

    let out = run(&["report", dir.path(), "--no-metadata", "--format", "pr"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("### rust-guardrails report"), "{stdout}");
    assert!(stdout.contains("| Check | Status | Detail |"), "{stdout}");
    assert!(stdout.contains("| `source` | PASS |"), "{stdout}");
    assert!(stdout.contains("**Findings:**"), "{stdout}");
}

#[test]
#[cfg(feature = "ast")]
fn gate_pr_format_renders_pass_markdown_table() {
    let dir = TempDir::new("gate-pr");
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn add(a: i32, b: i32) -> i32 { a + b }\n");
    dir.write("tests/it.rs", "#[test]\nfn adds() { assert_eq!(demo::add(1, 2), 3); }\n");

    let out = run(&["gate", dir.path(), "--skip", "fmt,clippy,test", "--format", "pr"]);
    assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("### rust-guardrails gate — PASS"), "{stdout}");
    assert!(stdout.contains("| Check | Status | Summary |"), "{stdout}");
    assert!(stdout.contains("| `source` | pass |"), "{stdout}");
    assert!(stdout.contains("`gate: PASS (skipped: fmt, clippy, test)`"), "{stdout}");
}

#[test]
#[cfg(unix)]
fn gate_runner_nextest_missing_reports_clean_fail() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("nextest-missing");
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn ok() -> u8 { 1 }\n");
    let fake_bin = TempDir::new("fake-cargo");
    let cargo_stub = fake_bin.0.join("cargo");
    std::fs::write(&cargo_stub, "#!/bin/sh\necho \"no such command: nextest\" >&2\nexit 101\n").unwrap();
    let mut perms = std::fs::metadata(&cargo_stub).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&cargo_stub, perms).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .env_remove("CARGO")
        .env("PATH", &fake_bin.0)
        .args(["gate", dir.path(), "--skip", "fmt,clippy", "--runner", "nextest", "--format", "pr"])
        .output()
        .expect("binary runs");
    assert_eq!(out.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("cargo-nextest not installed"), "{stdout}");
    assert!(stdout.contains("install cargo-nextest"), "{stdout}");
    assert!(stdout.contains("--runner cargo"), "{stdout}");
}

#[test]
fn watch_once_handles_non_git_fallback() {
    let dir = TempDir::new("watch-nongit");
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn ok() -> u8 { 1 }\n");

    let out = run(&["watch", dir.path(), "--once", "--format", "agent"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("[watch cycle 1] (full scan fallback)"), "{stdout}");
    assert!(stdout.contains("rust-guardrails report"), "{stdout}");
    assert!(stderr.contains("falling back to full source scan"), "{stderr}");
}

#[test]
fn watch_once_scans_git_changed_files() {
    let dir = TempDir::new("watch-git");
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn ok() -> u8 { 1 }\n");
    let git = |args: &[&str]| {
        let o = Command::new("git").arg("-C").arg(&dir.0).args(args).output().expect("git runs");
        assert!(o.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&o.stderr));
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    git(&["add", "."]);
    git(&["commit", "-m", "init"]);

    dir.write("src/added.rs", "pub fn bad(x: Option<u8>) -> u8 { x.unwrap() }\n");
    let out = run(&["watch", dir.path(), "--once", "--format", "agent"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[watch cycle 1] (changed vs HEAD)"), "{stdout}");
    assert!(stdout.contains("1 files"), "{stdout}");
}
