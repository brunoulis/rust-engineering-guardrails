//! `gate` and `report --format agent` end to end. Cargo-backed checks (fmt, clippy,
//! test) are skipped here: they build and run the target project, and their output
//! parsers have unit tests. The source checks and the test-count baseline run for real.

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(args).output().expect("binary runs")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
        Project(dir)
    }
    fn write(&self, rel: &str, content: &str) {
        std::fs::write(self.0.join(rel), content).unwrap();
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
    fn gate(&self, extra: &[&str]) -> Output {
        let mut args = vec!["gate", self.path(), "--skip", "fmt,clippy,test"];
        args.extend_from_slice(extra);
        run(&args)
    }
    fn baseline(&self) -> PathBuf {
        self.0.join(".rust-guardrails").join("gate-baseline.json")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CLEAN_LIB: &str = "pub fn parse(s: &str) -> Result<u8, std::num::ParseIntError> {\n    s.parse()\n}\n";
#[cfg(feature = "ast")]
const TESTS: &str = "#[test]\nfn a() {\n    assert_eq!(demo::parse(\"1\"), Ok(1));\n    assert!(demo::parse(\"x\").is_err());\n}\n#[test]\nfn b() {\n    assert_eq!(demo::parse(\"2\"), Ok(2));\n}\n";

#[test]
#[cfg(feature = "ast")]
fn shortcuts_fail_with_location_and_fix() {
    let p = Project::new("shortcuts");
    p.write("src/lib.rs", "pub fn parse(s: &str) -> Result<u8, String> {\n    Ok(s.parse().unwrap())\n}\npub fn later() -> u8 {\n    unimplemented!()\n}\npub fn read(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n");
    p.write("tests/it.rs", TESTS);
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    for line in [
        "FAIL  unfinished         1 occurrence(s)\n      src/lib.rs:5 unimplemented!()\n      fix: ",
        "FAIL  panic-in-result-fn 1 occurrence(s)\n      src/lib.rs:2 Ok(s.parse().unwrap())\n      fix: ",
        "FAIL  unsafe-docs        1 occurrence(s)\n      src/lib.rs:8 unsafe { *p }\n      fix: ",
        "skip  clippy             --skip\n",
        "pass  test-count         2 tests, 3 asserts, 0 ignored (no baseline yet",
        "gate: FAIL (unfinished, panic-in-result-fn, unsafe-docs)\n",
    ] {
        assert!(out.contains(line), "missing {line:?} in\n{out}");
    }
    assert!(!p.baseline().exists(), "a failing gate must not record a baseline");
}

#[test]
#[cfg(feature = "ast")]
fn weakened_tests_fail_against_the_last_passing_gate() {
    let p = Project::new("ratchet");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    let first = p.gate(&[]);
    assert_eq!(first.status.code(), Some(0), "{}", stdout(&first));
    assert!(stdout(&first).contains("gate: PASS (skipped: fmt, clippy, test)\n"), "{}", stdout(&first));
    assert!(p.baseline().is_file(), "a passing gate records the baseline");

    // An assert removed and a test ignored: both are reported, per file.
    p.write("tests/it.rs", "#[test]\nfn a() {\n    assert_eq!(demo::parse(\"1\"), Ok(1));\n}\n#[test]\n#[ignore]\nfn b() {\n    assert_eq!(demo::parse(\"2\"), Ok(2));\n}\n");
    let weakened = p.gate(&["--format", "json"]);
    let out = stdout(&weakened);
    assert_eq!(weakened.status.code(), Some(1), "{out}");
    assert!(out.contains("\"status\":\"FAIL\""), "{out}");
    assert!(out.contains("\"tests/it.rs: asserts 3 -> 2, ignored 0 -> 1\""), "{out}");
    let recorded = std::fs::read_to_string(p.baseline()).unwrap();
    assert!(recorded.contains("\"tests/it.rs\":{\"tests\":2,\"asserts\":3,\"ignored\":0}"), "a failing gate must not lower the baseline: {recorded}");

    // More tests pass and raise the baseline.
    p.write("tests/it.rs", &format!("{TESTS}#[test]\nfn c() {{\n    assert!(demo::parse(\"3\").is_ok());\n}}\n"));
    let more = p.gate(&[]);
    assert_eq!(more.status.code(), Some(0), "{}", stdout(&more));
    assert!(std::fs::read_to_string(p.baseline()).unwrap().contains("\"totals\":{\"tests\":3,\"asserts\":4,\"ignored\":0}"));
}

#[test]
#[cfg(feature = "ast")]
fn unreadable_baseline_is_an_error_not_a_fresh_start() {
    let p = Project::new("corrupt");
    p.write("src/lib.rs", CLEAN_LIB);
    std::fs::create_dir_all(p.baseline().parent().unwrap()).unwrap();
    std::fs::write(p.baseline(), "{\"tool\":\"something-else\"}").unwrap();
    let o = p.gate(&[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("expected rust-guardrails-gate schema_version 1"));
}

#[test]
#[cfg(not(feature = "ast"))]
fn core_build_cannot_pass_the_gate() {
    let p = Project::new("core");
    p.write("src/lib.rs", CLEAN_LIB);
    let o = p.gate(&[]);
    assert_eq!(o.status.code(), Some(1), "{}", stdout(&o));
    assert!(stdout(&o).contains("FAIL  source             AST engine unavailable"), "{}", stdout(&o));
    assert!(!p.baseline().exists());
}

/// A rust-anything bridge crate: its bindings are generated from `src/port.rs` and checked
/// by `rust-anything gate`; agents may edit only `port.rs`.
#[cfg(feature = "ast")]
fn rust_anything_crate(name: &str, schema: &str, port: &str) -> Project {
    let p = Project::new(name);
    p.write("rust-anything.json", &format!("{{\"schema\":\"{schema}\",\"language\":\"python\",\"exports\":[]}}"));
    p.write("src/lib.rs", "//! Python bindings: generated by rust-anything.\npub mod port;\nmod pyconv;\npub fn raw(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n");
    p.write("src/pyconv.rs", "//! Generated by rust-anything.\npub fn one(o: &[u8]) -> Result<u8, String> {\n    Ok(*o.first().expect(\"one entry\"))\n}\n");
    p.write("src/port.rs", port);
    p
}

#[cfg(feature = "ast")]
const PORT: &str = "pub fn parse(s: &str) -> Result<u8, String> {\n    s.parse().map_err(|e| format!(\"ValueError: {e}\"))\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn parses() {\n        assert_eq!(super::parse(\"1\"), Ok(1));\n    }\n}\n";

#[test]
#[cfg(feature = "ast")]
fn rust_anything_generated_bindings_are_left_to_its_gate() {
    let p = rust_anything_crate("ra-bridge", "rust-anything/bridge@1", PORT);
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "generated bindings the agent may not edit must not fail the gate:\n{out}");
    assert!(out.contains("pass  source             1 production files parsed (2 rust-anything generated binding file(s) left to `rust-anything gate`)"), "{out}");
    assert!(out.contains("pass  test-count         1 tests, 1 asserts, 0 ignored"), "{out}");
    let report = stdout(&run(&["report", p.path(), "--no-metadata", "--format", "agent", "--verbose"]));
    assert!(report.contains("2 rust-anything generated binding file(s) skipped (checked by `rust-anything gate`)"), "{report}");
    assert!(!report.contains("src/pyconv.rs") && !report.contains("src/lib.rs"), "{report}");
}

#[test]
#[cfg(feature = "ast")]
fn the_port_itself_is_still_checked_in_a_rust_anything_crate() {
    let p = rust_anything_crate("ra-port", "rust-anything/bridge@1", "pub fn parse(s: &str) -> Result<u8, String> {\n    Ok(s.parse().unwrap())\n}\n");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  panic-in-result-fn 1 occurrence(s)\n      src/port.rs:2 Ok(s.parse().unwrap())"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn only_bridge_manifests_mark_generated_files() {
    // A front-door state file generates no bindings in the crate: every file stays in scope.
    let p = rust_anything_crate("ra-front-door", "rust-anything/front-door@1", PORT);
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  panic-in-result-fn 1 occurrence(s)\n      src/pyconv.rs:3"), "{out}");
    assert!(out.contains("FAIL  unsafe-docs        1 occurrence(s)\n      src/lib.rs:5"), "{out}");
}

#[test]
fn gate_options_are_rejected_elsewhere() {
    let o = run(&["report", ".", "--skip", "fmt"]);
    assert_eq!(o.status.code(), Some(2));
    let o = run(&["gate", ".", "--skip", "lint"]);
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown check in --skip: lint"));
}

#[cfg(feature = "ast")]
fn sample() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("sample").to_string_lossy().into_owned()
}

#[test]
#[cfg(feature = "ast")]
fn agent_report_is_one_line_per_check_and_finding_group() {
    let o = run(&["report", &sample(), "--no-metadata", "--format", "agent", "--fail-on", "high"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("\nN/A        clippy      not requested (--with clippy); builds the project\n"), "{out}");
    assert!(out.contains("\nhigh    blocking_in_async src/lib.rs:39 -> "), "{out}");
    assert!(out.contains("info not listed (--verbose)"), "{out}");
    assert!(out.ends_with("fail-on high: FAIL\n"), "{out}");
    assert!(!out.contains("Limitations"), "limitations are --verbose only: {out}");
    let verbose = stdout(&run(&["report", &sample(), "--no-metadata", "--format", "agent", "--verbose"]));
    assert!(verbose.contains("\nLimitations:\n- The syntactic engine has no type information"), "{verbose}");
    assert!(verbose.len() > out.len());
}

// ---------------------------------------------------------------- project rules

#[test]
fn rules_are_bullets_shared_with_rust_anything() {
    let p = Project::new("rules");
    // A rules file rust-anything wrote: its header and prose are kept, its bullets are rules.
    std::fs::create_dir_all(p.0.join("rust")).unwrap();
    p.write("rust/RULES.md", "# Port rules\n\nBehavior the port must keep exactly.\n\n- keep trailing spaces in slugs\n");
    let o = run(&["rules", p.path(), "--add", "  return typed errors,   not String  ", "--add", "keep trailing spaces in slugs"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("added: return typed errors, not String\nalready present: keep trailing spaces in slugs\n2 project rule(s)"), "{out}");
    let text = std::fs::read_to_string(p.0.join("rust/RULES.md")).unwrap();
    assert_eq!(text, "# Port rules\n\nBehavior the port must keep exactly.\n\n- keep trailing spaces in slugs\n- return typed errors, not String\n");
    let json = stdout(&run(&["rules", p.path(), "--format", "json"]));
    assert!(json.contains("\"rules\":[\"keep trailing spaces in slugs\",\"return typed errors, not String\"],\"added\":[]"), "{json}");
}

#[test]
fn rules_from_a_bridge_crate_go_to_the_original_repository() {
    let p = Project::new("rules-bridge");
    let krate = p.0.join("rust").join("textkit-rs");
    std::fs::create_dir_all(&krate).unwrap();
    std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"textkit-rs\"\n").unwrap();
    std::fs::write(krate.join("rust-anything.json"), "{\"schema\":\"rust-anything/bridge@1\",\"root\":\"../..\"}").unwrap();
    assert_eq!(run(&["rules", krate.to_str().unwrap(), "--add", "no allocation per item"]).status.code(), Some(0));
    let text = std::fs::read_to_string(p.0.join("rust/RULES.md")).unwrap();
    assert!(text.starts_with("# Rust rules\n") && text.ends_with("- no allocation per item\n"), "{text}");
    assert!(!krate.join("rust").exists());
}

#[test]
fn rules_command_guides_old_explain_alias_users() {
    let o = run(&["rules", "clone_in_loop"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("rust-guardrails explain clone_in_loop"));
    assert_eq!(run(&["report", ".", "--add", "x"]).status.code(), Some(2));
}

#[test]
#[cfg(feature = "ast")]
fn gate_and_agent_report_remind_of_project_rules() {
    let p = Project::new("rules-reminder");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    assert!(stdout(&p.gate(&[])).lines().all(|l| !l.starts_with("rules:")), "no reminder without rules");
    run(&["rules", p.path(), "--add", "prefer iterators over index loops"]);
    let line = "rules: 1 project rule(s) in rust/RULES.md; read them with `rust-guardrails rules` before editing";
    assert!(stdout(&p.gate(&[])).contains(line));
    assert!(stdout(&run(&["report", p.path(), "--no-metadata", "--format", "agent"])).contains(line));
}

// ---------------------------------------------------------------- stall detection

#[test]
#[cfg(feature = "ast")]
fn three_changes_that_do_not_reduce_failures_stall_the_gate() {
    let p = Project::new("stall");
    p.write("tests/it.rs", TESTS);
    let attempt = |n: usize| {
        // Each attempt changes the code but keeps the same two unjustified panics.
        p.write("src/lib.rs", &format!("pub fn parse(s: &str) -> Result<u8, String> {{\n    let _v = {n};\n    Ok(s.parse().unwrap())\n}}\npub fn other() -> Result<u8, String> {{\n    Ok(\"1\".parse().unwrap())\n}}\n"));
        stdout(&p.gate(&[]))
    };
    for n in 1..=3 {
        assert!(!attempt(n).contains("stalled:"), "attempt {n}");
    }
    // Rerunning without a change is not another attempt.
    assert!(!stdout(&p.gate(&[])).contains("stalled:"));
    let out = attempt(4);
    assert!(
        out.contains("stalled: the last 3 changes did not get below 2 failing item(s) (now 2); stop editing, show the user what still fails and ask how to proceed\ngate: FAIL"),
        "{out}"
    );
    assert!(stdout(&p.gate(&["--format", "json"])).contains("\"failing_items\":2,\"stalled\":true"));
    let history = p.0.join(".rust-guardrails").join("gate-history.jsonl");
    assert!(history.is_file());
    assert_eq!(std::fs::read_to_string(p.0.join(".rust-guardrails").join(".gitignore")).unwrap().lines().last(), Some("gate-history.jsonl"));
    // Progress clears the stall; a pass clears the history.
    p.write("src/lib.rs", "pub fn parse(s: &str) -> Result<u8, String> {\n    Ok(s.parse().unwrap())\n}\n");
    assert!(!stdout(&p.gate(&[])).contains("stalled:"));
    p.write("src/lib.rs", CLEAN_LIB);
    assert_eq!(p.gate(&[]).status.code(), Some(0));
    assert!(!history.exists());
}

// ---------------------------------------------------------------- known differences

#[cfg(feature = "ast")]
const KNOWN_DIFF: &str = "{\"fn\": \"parse\", \"args\": [\"x\"], \"actual\": {\"ok\": 0}, \"reason\": \"the user approved returning 0\"}\n";

#[test]
#[cfg(feature = "ast")]
fn known_diffs_need_a_reason_and_new_ones_are_named() {
    let p = Project::new("known-diffs");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    p.write("known-diffs.jsonl", &format!("{KNOWN_DIFF}{{\"fn\": \"parse\", \"args\": [\"y\"], \"actual\": {{\"ok\": 1}}}}\n{KNOWN_DIFF}"));
    let out = stdout(&p.gate(&[]));
    assert!(
        out.contains("FAIL  known-diffs        2 malformed entries\n      known-diffs.jsonl:2: needs a `reason`: why the code is meant to differ here\n      known-diffs.jsonl:3: `parse` with these args is listed twice\n"),
        "{out}"
    );
    p.write("known-diffs.jsonl", KNOWN_DIFF);
    let first = stdout(&p.gate(&[]));
    assert!(first.contains("pass  known-diffs        1 intended difference(s), each with a reason") && first.ends_with("gate: PASS (skipped: fmt, clippy, test)\n"), "{first}");
    assert!(!first.contains("added since"), "nothing to compare on the first passing gate: {first}");
    p.write("known-diffs.jsonl", &format!("{KNOWN_DIFF}{}", KNOWN_DIFF.replace("[\"x\"]", "[\"z\"]")));
    let second = stdout(&p.gate(&[]));
    assert!(second.contains("known-diffs: 1 entry added since the last passing gate;"), "{second}");
    assert!(std::fs::read_to_string(p.baseline()).unwrap().contains("\"known_diffs\":2"));
}

#[test]
#[cfg(feature = "ast")]
fn known_diffs_of_bridge_crates_are_left_to_rust_anything() {
    let p = rust_anything_crate("ra-known", "rust-anything/bridge@1", PORT);
    p.write("known-diffs.jsonl", "{\"fn\": \"parse\"}\n");
    let out = stdout(&p.gate(&[]));
    assert!(!out.contains("known-diffs"), "{out}");
}
