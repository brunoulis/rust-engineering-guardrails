//! `stop-hook`: the Claude Code Stop hook that asks for the gate when Rust changed since its
//! last pass. It must never build, never loop and never block on its own errors.
#![cfg(feature = "ast")]

#[path = "../src/json.rs"]
#[allow(dead_code)]
mod json;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_rust-guardrails");
const LIB: &str = "pub fn one() -> u8 {\n    1\n}\n";

struct Repo(PathBuf);

impl Repo {
    /// A committed crate at `crate_dir` inside a fresh Git repository.
    fn new(name: &str, crate_dir: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-stop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let r = Repo(dir);
        r.write(&format!("{crate_dir}/Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
        r.write(&format!("{crate_dir}/src/lib.rs"), LIB);
        r.write("README.md", "demo\n");
        r.git(&["init", "-q"]);
        r.git(&["add", "-A"]);
        r.git(&["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "init"]);
        r
    }
    fn write(&self, rel: &str, content: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }
    fn git(&self, args: &[&str]) {
        assert!(Command::new("git").arg("-C").arg(&self.0).args(args).output().unwrap().status.success(), "git {args:?}");
    }
    fn gate(&self, dir: &str, extra: &[&str]) -> Output {
        Command::new(BIN).arg("gate").arg(self.0.join(dir)).args(["--skip", "fmt,clippy,test"]).args(extra).output().unwrap()
    }
    fn stop(&self, extra: &str) -> Output {
        hook(&format!("{{\"hook_event_name\":\"Stop\",\"cwd\":{}{extra}}}", quoted(&self.0)), &self.0)
    }
    /// The reason sent to Claude, or `None` when the hook lets it stop.
    fn asked(&self, extra: &str) -> Option<String> {
        let o = self.stop(extra);
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let out = String::from_utf8(o.stdout).unwrap();
        if out.is_empty() {
            return None;
        }
        let v = json::parse(&out).unwrap();
        assert_eq!(v.str_of("decision"), "block");
        Some(v.str_of("reason").to_string())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn quoted(p: &Path) -> String {
    json::Value::from(p.to_str().unwrap()).to_json()
}

fn hook(input: &str, project: &Path) -> Output {
    let mut child = Command::new(BIN).arg("stop-hook").env("CLAUDE_PROJECT_DIR", project).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

/// `--skip` leaves the pass incomplete, so tests that need a full pass record one by hand.
fn record_full_pass(r: &Repo, dir: &str) {
    let path = r.0.join(dir).join(".rust-guardrails").join("gate-history.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"skipped\":\"fmt, clippy, test\""), "{text}");
    std::fs::write(&path, text.replace("fmt, clippy, test", "")).unwrap();
}

#[test]
fn silent_without_rust_changes() {
    let r = Repo::new("clean", ".");
    assert_eq!(r.asked(""), None);
    r.write("README.md", "only docs changed\n");
    assert_eq!(r.asked(""), None);
    assert!(!r.0.join(".rust-guardrails").exists(), "a silent hook writes nothing");
}

#[test]
fn asks_once_per_source_state_with_the_command_to_run() {
    let r = Repo::new("once", ".");
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    let reason = r.asked("").expect("changed Rust without a gate");
    assert!(reason.contains("src/lib.rs"), "{reason}");
    assert!(reason.contains(" gate \"") && reason.contains("rust-guardrails"), "{reason}");
    assert_eq!(r.asked(""), None, "the same state is not asked about twice");
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    3\n}\n");
    assert!(r.asked("").is_some(), "a new edit is a new state");
}

#[test]
fn never_blocks_a_continuation_a_plan_or_background_work() {
    let r = Repo::new("loop", ".");
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    assert_eq!(r.asked(",\"stop_hook_active\":true"), None);
    assert_eq!(r.asked(",\"permission_mode\":\"plan\""), None);
    assert_eq!(r.asked(",\"background_tasks\":[{\"id\":\"a\",\"type\":\"shell\",\"status\":\"running\"}]"), None);
    assert!(r.asked(",\"background_tasks\":[]").is_some());
}

#[test]
fn a_full_pass_on_this_source_is_enough_and_an_incomplete_or_stale_one_is_not() {
    let r = Repo::new("pass", ".");
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    assert!(r.gate(".", &[]).status.success());
    let reason = r.asked("").expect("skipped checks are not a pass");
    assert!(reason.contains("skipped: fmt, clippy, test"), "{reason}");

    assert!(r.gate(".", &[]).status.success());
    record_full_pass(&r, ".");
    assert_eq!(r.asked(""), None);
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    4\n}\n");
    assert!(r.asked("").is_some(), "edited after the pass");
}

#[test]
fn a_failing_gate_is_named_until_it_stalls() {
    let r = Repo::new("fail", ".");
    let body = |n: u8| format!("pub fn one() -> u8 {{\n    let _ = {n};\n    todo!()\n}}\n");
    r.write("src/lib.rs", &body(0));
    assert_eq!(r.gate(".", &[]).status.code(), Some(1));
    let reason = r.asked("").unwrap();
    assert!(reason.contains("gate: FAIL (unfinished)"), "{reason}");
    for n in 1..=3 {
        r.write("src/lib.rs", &body(n));
        r.gate(".", &[]);
    }
    assert_eq!(r.asked(""), None, "a stalled gate means stop and ask the user");
}

#[test]
fn a_gate_run_on_the_changed_crate_or_with_excludes_counts() {
    let r = Repo::new("nested", "crates/a");
    r.write("crates/a/src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    r.write("crates/a/src/gen.rs", "pub fn two() -> u8 {\n    2\n}\n");
    let reason = r.asked("").unwrap();
    assert!(reason.contains("crates/a\""), "names the crate to gate: {reason}");
    assert!(r.gate("crates/a", &["--exclude", "src/gen.rs"]).status.success());
    record_full_pass(&r, "crates/a");
    assert_eq!(r.asked(""), None);
}

#[test]
fn its_own_errors_never_block() {
    let r = Repo::new("errors", ".");
    let bad = hook("not json", &r.0);
    assert_eq!(bad.status.code(), Some(1), "exit 2 would block Claude");
    assert!(bad.stdout.is_empty());
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    r.write(".rust-rails.toml", "not valid toml\n");
    assert!(r.asked("").is_some(), "a broken config does not matter to the hook");
    let unknown = Command::new(BIN).args(["stop-hook", "--nope"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!(unknown.status.code(), Some(1));
}

#[test]
fn settings_print_a_ready_exec_form_hook() {
    let o = Command::new(BIN).args(["stop-hook", "--settings"]).output().unwrap();
    assert!(o.status.success());
    let v = json::parse(std::str::from_utf8(&o.stdout).unwrap()).unwrap();
    let hook = &v.path(&["hooks", "Stop"]).unwrap().as_array()[0].get("hooks").unwrap().as_array()[0];
    assert_eq!(hook.str_of("type"), "command");
    assert!(Path::new(hook.str_of("command")).is_file(), "absolute path to this binary");
    assert_eq!(hook.get("args").unwrap().as_array()[0].as_str(), Some("stop-hook"));
}

/// A project-level install puts this auditor's own crate inside the audited project.
#[test]
fn the_skill_installed_in_a_project_is_not_project_code() {
    let r = Repo::new("installed", ".");
    for base in [".claude/skills/rust-engineering-guardrails", ".agents/skills/rust-engineering-guardrails"] {
        r.write(&format!("{base}/SKILL.md"), "---\nname: rust-engineering-guardrails\n---\n");
        r.write(&format!("{base}/tools/rust-guardrails/Cargo.toml"), "[package]\nname = \"rust-guardrails\"\nversion = \"0.0.0\"\n");
        r.write(&format!("{base}/tools/rust-guardrails/src/main.rs"), "fn main() {\n    todo!()\n}\n");
    }
    assert_eq!(r.asked(""), None, "installing the skill is not a Rust change");
    let o = r.gate(".", &[]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success(), "{out}");
    assert!(out.contains("1 production files parsed"), "{out}");
    // Near miss: another skill's Rust, or a crate that merely has a SKILL.md, stays in scope.
    r.write(".claude/skills/other/SKILL.md", "---\nname: other\n---\n");
    r.write(".claude/skills/other/src/lib.rs", LIB);
    assert!(String::from_utf8_lossy(&r.gate(".", &[]).stdout).contains("2 production files parsed"));
}

/// The project's own test edits a source file, as an agent could while a gate runs in the
/// background: the pass covers the source the gate started from, not the edited one.
#[test]
fn an_edit_during_the_gate_is_not_covered_by_its_pass() {
    let r = Repo::new("midrun", ".");
    r.write("src/lib.rs", "pub fn one() -> u8 {\n    2\n}\n");
    r.write("tests/it.rs", "#[test]\nfn edits() {\n    assert_eq!(demo::one(), 2);\n    std::fs::write(\"src/lib.rs\", \"pub fn one() -> u8 {\\n    3\\n}\\n\").unwrap();\n}\n");
    std::fs::write(r.0.join("Cargo.lock"), "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n").unwrap();
    let o = Command::new(BIN).arg("gate").arg(&r.0).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(r.asked("").is_some());
}
