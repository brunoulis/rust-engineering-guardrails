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
        "pass  test-count         2 tests, 3 asserts, 0 ignored, 2 strong / 1 weak (no baseline yet",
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
    assert!(recorded.contains("\"tests/it.rs\":{\"tests\":2,\"asserts\":3,\"ignored\":0,\"strong\":2,\"weak\":1}"), "a failing gate must not lower the baseline: {recorded}");

    // More tests pass and raise the baseline.
    p.write("tests/it.rs", &format!("{TESTS}#[test]\nfn c() {{\n    assert!(demo::parse(\"3\").is_ok());\n}}\n"));
    let more = p.gate(&[]);
    assert_eq!(more.status.code(), Some(0), "{}", stdout(&more));
    assert!(stdout(&more).contains("1 more weak assert(s) than at the last passing gate"), "{}", stdout(&more));
    assert!(std::fs::read_to_string(p.baseline()).unwrap().contains("\"totals\":{\"tests\":3,\"asserts\":4,\"ignored\":0,\"strong\":2,\"weak\":2}"));
}

#[test]
#[cfg(feature = "ast")]
fn replacing_assert_eq_by_is_ok_fails() {
    let p = Project::new("weak-asserts");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    let first = p.gate(&[]);
    assert_eq!(first.status.code(), Some(0), "{}", stdout(&first));

    p.write("tests/it.rs", &TESTS.replace("assert_eq!(demo::parse(\"1\"), Ok(1));", "assert!(demo::parse(\"1\").is_ok());"));
    let weakened = p.gate(&[]);
    let out = stdout(&weakened);
    assert_eq!(weakened.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  test-count"), "{out}");
    assert!(out.contains("tests/it.rs: strong asserts 2 -> 1, weak asserts 1 -> 2"), "{out}");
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
    assert!(out.contains("pass  source             1 production files parsed (2 generated binding file(s) left to rust-anything gate)"), "{out}");
    assert!(out.contains("pass  test-count         1 tests, 1 asserts, 0 ignored"), "{out}");
    let report = stdout(&run(&["report", p.path(), "--no-metadata", "--format", "agent", "--verbose"]));
    assert!(report.contains("2 generated binding file(s) skipped (left to rust-anything gate)"), "{report}");
    assert!(!report.contains("src/pyconv.rs") && !report.contains("src/lib.rs"), "{report}");
}

/// A fast-anything port: `.fast/ports/demo/`, with `src/port.rs` for most languages (then
/// `src/lib.rs` is generated glue) and without it for Python and Node/TS (`lib.rs` is the port).
#[cfg(feature = "ast")]
fn fast_anything_port(name: &str, with_port_rs: bool) -> Project {
    let p = Project::new(name);
    let src = p.0.join(".fast").join("ports").join("demo").join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.parent().unwrap().join("Cargo.toml"), "[package]\nname = \"demo-port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(src.join("lib.rs"), "pub fn parse(s: &str) -> Result<u8, String> {\n    Ok(s.parse().unwrap())\n}\n").unwrap();
    if with_port_rs {
        std::fs::write(src.join("port.rs"), "pub fn double(n: u8) -> u8 {\n    n.wrapping_mul(2)\n}\n").unwrap();
    }
    p.write("src/lib.rs", CLEAN_LIB);
    p
}

#[test]
#[cfg(feature = "ast")]
fn fast_anything_glue_is_left_to_it() {
    let p = fast_anything_port("fa-glue", true);
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "generated glue the agent may not edit must not fail the gate:\n{out}");
    assert!(out.contains("pass  source             2 production files parsed (1 generated binding file(s) left to fast-anything verify)"), "{out}");
    let report = stdout(&run(&["report", p.path(), "--no-metadata", "--format", "agent", "--verbose"]));
    assert!(report.contains("1 generated binding file(s) skipped (left to fast-anything verify)"), "{report}");
}

#[test]
#[cfg(feature = "ast")]
fn hardcoded_answers_to_recorded_calls_fail() {
    let p = fast_anything_port("fa-recorded", false);
    // fast-anything git-ignores its recordings; the gate must read them by path.
    p.write(".gitignore", "*.jsonl\n");
    p.write(
        ".fast/ports/demo/src/lib.rs",
        "pub fn answer(q: &str) -> String {\n    match q {\n        \"first question\" => \"the first answer\".into(),\n        \"second question\" => \"the second answer\".into(),\n        _ => \"the third answer\".into(),\n    }\n}\n",
    );
    p.write(
        ".fast/ports/demo/recordings.jsonl",
        "{\"args\":[\"first question\"],\"result\":\"the first answer\"}\n{\"args\":[\"second question\"],\"result\":\"the second answer\"}\n{\"args\":[\"x\"],\"result\":\"the third answer\"}\n",
    );
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  recorded-literals  3 results the tests expect are written into the code\n      .fast/ports/demo/src/lib.rs:3 \"the first answer\""), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn python_ports_are_checked() {
    let p = fast_anything_port("fa-python", false);
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  panic-in-result-fn 1 occurrence(s)\n      .fast/ports/demo/src/lib.rs:2"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn both_tools_are_named_when_both_skip_files() {
    let p = rust_anything_crate("ra-and-fa", "rust-anything/bridge@1", PORT);
    let src = p.0.join(".fast").join("ports").join("demo").join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.parent().unwrap().join("Cargo.toml"), "[package]\nname = \"demo-port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(src.join("lib.rs"), "pub fn raw() {}\n").unwrap();
    std::fs::write(src.join("port.rs"), "pub fn double(n: u8) -> u8 {\n    n.wrapping_mul(2)\n}\n").unwrap();
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("(3 generated binding file(s) left to rust-anything gate and fast-anything verify)"), "{out}");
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
    // Progress clears the stall; a pass clears the attempts.
    p.write("src/lib.rs", "pub fn parse(s: &str) -> Result<u8, String> {\n    Ok(s.parse().unwrap())\n}\n");
    assert!(!stdout(&p.gate(&[])).contains("stalled:"));
    p.write("src/lib.rs", CLEAN_LIB);
    assert_eq!(p.gate(&[]).status.code(), Some(0));
    let left = std::fs::read_to_string(&history).unwrap();
    assert_eq!(left.lines().count(), 1, "only the last result remains: {left}");
    assert!(left.starts_with("{\"last\":{\"verdict\":\"gate: PASS"), "{left}");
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
    // An entry may also name the feature/cfg set it was compared under.
    let with_cfg = KNOWN_DIFF.replace("[\"x\"]", "[\"z\"]").replace("\"reason\"", "\"cfg\": \"default\", \"reason\"");
    p.write("known-diffs.jsonl", &format!("{KNOWN_DIFF}{with_cfg}"));
    let second = stdout(&p.gate(&[]));
    assert!(second.contains("pass  known-diffs        2 intended difference(s), each with a reason"), "{second}");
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

// ---------------------------------------------------------------- shortcuts AI-written code takes

#[cfg(feature = "ast")]
fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=gate-test", "-c", "user.email=gate-test@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
#[cfg(feature = "ast")]
fn results_the_tests_expect_cannot_be_written_into_the_code() {
    let p = Project::new("hardcoded");
    p.write("src/lib.rs", "pub fn answer(q: &str) -> String {\n    match q {\n        \"first question\" => \"the first answer\".into(),\n        \"second question\" => \"the second answer\".into(),\n        _ => \"the third answer\".into(),\n    }\n}\n");
    p.write("tests/it.rs", "#[test]\nfn answers() {\n    assert_eq!(demo::answer(\"first question\"), \"the first answer\");\n    assert_eq!(demo::answer(\"second question\"), \"the second answer\");\n    assert_eq!(demo::answer(\"x\"), \"the third answer\");\n}\n");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  recorded-literals  3 results the tests expect are written into the code\n      src/lib.rs:3 \"the first answer\""), "{out}");
    // A legitimate constant is marked; two remaining matches stay below the threshold.
    p.write("src/lib.rs", "pub fn answer(q: &str) -> String {\n    match q {\n        // recorded-literal: the documented greeting\n        \"first question\" => \"the first answer\".into(),\n        \"second question\" => \"the second answer\".into(),\n        _ => \"the third answer\".into(),\n    }\n}\n");
    assert!(stdout(&p.gate(&[])).contains("pass  recorded-literals  2 result(s) also expected by tests (fails from 3)"));
    p.write("src/lib.rs", "pub fn answer(_: &str) -> String {\n    include_str!(\"../cases.jsonl\").into()\n}\n");
    assert!(stdout(&p.gate(&[])).contains("FAIL  recorded-literals  production code reads the recording\n      src/lib.rs:2 include_str!(\"../cases.jsonl\")"));
}

#[test]
#[cfg(feature = "ast")]
fn fixtures_cannot_change_without_the_users_approval() {
    let p = Project::new("fixtures");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    std::fs::create_dir_all(p.0.join("tests/fixtures")).unwrap();
    p.write("tests/fixtures/expected.json", "{\"total\": 3}\n");
    assert!(stdout(&p.gate(&[])).contains("pass  fixtures           0 protected file(s) unchanged (1 new, recorded when the gate passes)"));
    p.write("tests/fixtures/expected.json", "{\"total\": 4}\n");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  fixtures           1 protected file(s) changed\n      tests/fixtures/expected.json: changed since the last passing gate"), "{out}");
    assert!(stdout(&p.gate(&["--accept-fixture", "tests/fixtures/expected.json"])).contains("pass  fixtures           1 protected file(s) unchanged"));
    assert!(stdout(&p.gate(&[])).contains("pass  fixtures           1 protected file(s) unchanged"), "the approved content is the new baseline");
}

#[test]
#[cfg(feature = "ast")]
fn new_error_paths_need_a_test_that_names_them() {
    let p = Project::new("error-tests");
    let lib = |extra: &str| {
        format!("pub enum E {{ Empty, Range{extra} }}\npub fn level(s: &str) -> Result<u8, E> {{\n    if s.is_empty() {{ return Err(E::Empty); }}\n    if s.len() > 3 {{ return Err(E::Range); }}\n{}    s.parse().map_err(|_| E::Range)\n}}\n", if extra.is_empty() { "" } else { "    if s == \"?\" { return Err(E::Unknown); }\n" })
    };
    p.write("src/lib.rs", &lib(""));
    p.write("tests/it.rs", "#[test]\nfn empty() {\n    assert!(matches!(demo::level(\"\"), Err(demo::E::Empty)));\n}\n");
    let first = stdout(&p.gate(&[]));
    assert!(first.contains("pass  error-tests        3 error path(s), 1 without a test (recorded as existing debt on this first gate)"), "{first}");
    p.write("src/lib.rs", &lib(", Unknown"));
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  error-tests        1 new error path(s) without a test\n      src/lib.rs:5 Err(E::Unknown): no test names `Unknown`"), "{out}");
    p.write(
        "tests/it.rs",
        "#[test]\nfn empty() {\n    assert!(matches!(demo::level(\"\"), Err(demo::E::Empty)));\n    assert!(matches!(demo::level(\"?\"), Err(demo::E::Unknown)));\n}\n",
    );
    assert!(stdout(&p.gate(&[])).contains("pass  error-tests        4 error path(s), 1 without a test"));
}

/// A ledger whose errors all come from combinators; `extra` adds variants, `body` statements.
#[cfg(feature = "ast")]
fn ledger(extra: &str, body: &str) -> String {
    format!(
        "pub enum LedgerError {{ NoAccount, BadAmount, Overdrawn{extra} }}\npub fn post(id: Option<u32>, amount: &str, balance: u32) -> Result<u32, LedgerError> {{\n    id.ok_or(LedgerError::NoAccount)?;\n    let n: u32 = amount.parse().map_err(|_| LedgerError::BadAmount)?;\n    let left = balance.checked_sub(n).ok_or_else(|| LedgerError::Overdrawn)?;\n{body}    Ok(left)\n}}\n"
    )
}

#[cfg(feature = "ast")]
const LEDGER_TESTS: &str = "#[test]\nfn posts() {\n    assert!(matches!(demo::post(None, \"1\", 3), Err(demo::LedgerError::NoAccount)));\n    assert_eq!(demo::post(Some(1), \"1\", 3).ok(), Some(2));\n}\n";

/// The baseline auditor 1.3.0 and earlier wrote for `LEDGER_TESTS`: `untested_errors` holds
/// only what `Err(..)`, `bail!` and `anyhow!` showed, with no detection version.
#[cfg(feature = "ast")]
fn write_old_baseline(p: &Project, untested: &str) {
    std::fs::create_dir_all(p.0.join(".rust-guardrails")).unwrap();
    let counts = "{\"tests\":1,\"asserts\":2,\"ignored\":0,\"strong\":2,\"weak\":0}";
    std::fs::write(
        p.baseline(),
        format!("{{\"tool\":\"rust-guardrails-gate\",\"schema_version\":1,\"totals\":{counts},\"files\":{{\"tests/it.rs\":{counts}}},\"known_diffs\":null,\"fixtures\":{{}},\"untested_errors\":[{untested}]}}\n"),
    )
    .unwrap();
}

#[test]
#[cfg(feature = "ast")]
fn errors_built_by_combinators_need_a_test_that_names_them() {
    let p = Project::new("combinator-errors");
    p.write("src/lib.rs", &ledger("", ""));
    p.write("tests/it.rs", LEDGER_TESTS);
    let first = stdout(&p.gate(&[]));
    assert!(first.contains("pass  error-tests        3 error path(s), 2 without a test (recorded as existing debt on this first gate)"), "{first}");
    for (new, line) in [
        ("left.checked_add(1).ok_or(LedgerError::New)?;", "src/lib.rs:6 .ok_or(LedgerError::New): no test names `New`"),
        ("left.checked_add(1).ok_or_else(|| LedgerError::New { left })?;", "src/lib.rs:6 .ok_or_else(LedgerError::New): no test names `New`"),
        ("u8::try_from(left).map_err(|_| LedgerError::New)?;", "src/lib.rs:6 .map_err(LedgerError::New): no test names `New`"),
    ] {
        p.write("src/lib.rs", &ledger(", New", &format!("    {new}\n")));
        let out = stdout(&p.gate(&[]));
        assert!(out.contains(&format!("FAIL  error-tests        1 new error path(s) without a test\n      {line}\n")), "{out}");
    }
    // The same error written another way is the same recorded debt, not a new error.
    p.write("src/lib.rs", &ledger("", "").replace(".ok_or_else(|| LedgerError::Overdrawn)?", ".map_or(Err(LedgerError::Overdrawn), Ok)?"));
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("pass  error-tests        3 error path(s), 2 without a test\n"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn an_old_baseline_accepts_newly_detected_error_paths_once() {
    let p = Project::new("old-baseline-errors");
    p.write("src/lib.rs", &ledger("", ""));
    p.write("tests/it.rs", LEDGER_TESTS);
    write_old_baseline(&p, "");
    let upgraded = p.gate(&[]);
    let out = stdout(&upgraded);
    assert_eq!(upgraded.status.code(), Some(0), "{out}");
    assert!(
        out.contains("pass  error-tests        3 error path(s), 2 without a test (2 newly detected, recorded as existing debt: the baseline predates `ok_or`/`ok_or_else`/`map_err` detection)\n      src/lib.rs:4 .map_err(LedgerError::BadAmount)\n      src/lib.rs:5 .ok_or_else(LedgerError::Overdrawn)\n"),
        "{out}"
    );
    // Once: the next run is quiet, and a new path is a new error.
    let again = stdout(&p.gate(&[]));
    assert!(again.contains("pass  error-tests        3 error path(s), 2 without a test\n"), "{again}");
    p.write("src/lib.rs", &ledger(", Frozen", "    left.checked_add(1).ok_or(LedgerError::Frozen)?;\n"));
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  error-tests        1 new error path(s) without a test\n      src/lib.rs:6 .ok_or(LedgerError::Frozen): no test names `Frozen`"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn an_old_baseline_still_rejects_what_it_could_detect() {
    let p = Project::new("old-baseline-strict");
    p.write("src/lib.rs", &ledger(", Frozen", "    if left == 7 { return Err(LedgerError::Frozen); }\n"));
    p.write("tests/it.rs", LEDGER_TESTS);
    write_old_baseline(&p, "");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  error-tests        1 new error path(s) without a test\n      src/lib.rs:6 Err(LedgerError::Frozen): no test names `Frozen`"), "{out}");
    write_old_baseline(&p, "\"src/lib.rs|variant:Frozen\"");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("pass  error-tests        4 error path(s), 3 without a test (2 newly detected"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn a_committed_old_baseline_does_not_keep_accepting_new_paths() {
    let p = Project::new("old-baseline-head");
    p.write("src/lib.rs", &ledger("", ""));
    p.write("tests/it.rs", LEDGER_TESTS);
    write_old_baseline(&p, "");
    git(&p.0, &["init", "-q"]);
    git(&p.0, &["add", "-A"]);
    git(&p.0, &["commit", "-q", "-m", "start"]);
    assert!(stdout(&p.gate(&[])).contains("(2 newly detected"));
    // `HEAD` still holds the old format; the upgraded working copy decides for combinators.
    p.write("src/lib.rs", &ledger(", Frozen", "    left.checked_add(1).ok_or(LedgerError::Frozen)?;\n"));
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  error-tests        1 new error path(s) without a test\n      src/lib.rs:6 .ok_or(LedgerError::Frozen)"), "{out}");
    // An entry added there by hand does not accept an `Err(..)` that `HEAD` could detect.
    p.write("src/lib.rs", &ledger(", Frozen", "    if left == 7 { return Err(LedgerError::Frozen); }\n"));
    let edited = std::fs::read_to_string(p.baseline()).unwrap().replace("\"untested_errors\":[", "\"untested_errors\":[\"src/lib.rs|variant:Frozen\",");
    std::fs::write(p.baseline(), edited).unwrap();
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  error-tests        1 new error path(s) without a test\n      src/lib.rs:6 Err(LedgerError::Frozen)"), "{out}");
    // Once committed, the upgraded baseline decides alone.
    p.write("src/lib.rs", &ledger("", ""));
    std::fs::remove_file(p.baseline()).unwrap();
    assert!(stdout(&p.gate(&[])).contains("(2 newly detected"));
    git(&p.0, &["commit", "-q", "-am", "upgrade"]);
    std::fs::remove_file(p.baseline()).unwrap();
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("pass  error-tests        3 error path(s), 2 without a test\n"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn an_invalid_detection_version_is_an_error() {
    let p = Project::new("bad-detection-version");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    assert_eq!(p.gate(&[]).status.code(), Some(0));
    let text = std::fs::read_to_string(p.baseline()).unwrap();
    assert!(text.contains("\"error_detection\":2"), "{text}");
    std::fs::write(p.baseline(), text.replace("\"error_detection\":2", "\"error_detection\":\"new\"")).unwrap();
    let o = p.gate(&[]);
    assert_eq!(o.status.code(), Some(2), "{}", stdout(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("error_detection: expected a whole number"));
}

#[test]
#[cfg(feature = "ast")]
fn pure_modules_must_forbid_unsafe() {
    let p = Project::new("pure");
    p.write("src/lib.rs", "pub mod domain;\npub use domain::parse;\n");
    std::fs::create_dir_all(p.0.join("src/domain")).unwrap();
    p.write("src/domain/mod.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    let out = stdout(&p.gate(&["--pure", "src/domain/*"]));
    assert!(out.contains("FAIL  pure-modules       1 pure module(s) allow unsafe code\n      src/domain/mod.rs: no `#![forbid(unsafe_code)]` here or in its crate root"), "{out}");
    p.write("src/domain/mod.rs", &format!("#![forbid(unsafe_code)]\n{CLEAN_LIB}"));
    assert!(stdout(&p.gate(&["--pure", "src/domain/*"])).contains("pass  pure-modules       1 module(s) forbid unsafe code"));
    assert!(stdout(&p.gate(&["--pure", "src/domian/*"])).contains("FAIL  pure-modules       gate.pure matches no production file"), "a mistyped glob is not a pass");
}

#[test]
#[cfg(feature = "ast")]
fn changes_outside_the_write_scope_fail_and_the_committed_baseline_counts() {
    let p = Project::new("scope");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    git(&p.0, &["init", "-q"]);
    assert_eq!(p.gate(&[]).status.code(), Some(0));
    git(&p.0, &["add", "-A"]);
    git(&p.0, &["commit", "-q", "-m", "start"]);
    p.write("src/lib.rs", &format!("{CLEAN_LIB}// changed\n"));
    p.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.2.0\"\nedition = \"2021\"\n");
    let out = stdout(&p.gate(&["--write-scope", "src/*"]));
    assert!(out.contains("FAIL  write-scope        1 changed file(s) outside the agreed scope\n      Cargo.toml: outside gate.write_scope"), "{out}");
    git(&p.0, &["checkout", "--", "Cargo.toml"]);
    let inside = stdout(&p.gate(&["--write-scope", "src/*"]));
    assert!(inside.contains("pass  write-scope        1 changed file(s) against HEAD, all within gate.write_scope"), "{inside}");
    // Deleting the working baseline does not lower what the gate requires: HEAD still counts.
    std::fs::remove_file(p.baseline()).unwrap();
    p.write("tests/it.rs", "#[test]\nfn a() {\n    assert_eq!(demo::parse(\"1\"), Ok(1));\n}\n");
    let out = stdout(&p.gate(&[]));
    assert!(
        out.contains("FAIL  test-count         1 tests, 1 asserts, 0 ignored, 1 strong / 0 weak; last passing gate had 2 tests, 3 asserts, 0 ignored, 2 strong / 1 weak"),
        "{out}"
    );
}

/// Builds and runs the target's tests three times; run with `cargo test -- --ignored`.
#[test]
#[ignore = "builds and runs a temporary crate"]
fn repeat_catches_a_flaky_test() {
    let p = Project::new("repeat-flaky");
    p.write(
        "src/lib.rs",
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn flaky() {\n        let path = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/runs\");\n        let n: u32 = std::fs::read_to_string(path).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0) + 1;\n        std::fs::write(path, n.to_string()).unwrap();\n        assert!(n % 2 == 0, \"odd run {n}\");\n    }\n}\n",
    );
    let lock = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(&p.0).output().unwrap();
    assert!(lock.status.success(), "{}", String::from_utf8_lossy(&lock.stderr));
    // Quiet as SKILL.md suggests for PowerShell: failing tests must still be named.
    let out = stdout(
        &Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["gate", p.path(), "--repeat", "3", "--skip", "fmt,clippy"]).env("CARGO_TERM_QUIET", "true").output().unwrap(),
    );
    assert!(out.contains("FAIL  test"), "{out}");
    assert!(out.contains("flaky — failed 2 of 3 runs (intermittent)"), "{out}");
}

/// An extension crate (detected through its manifest; no dependency is fetched) whose test
/// binary needs Python symbols no linker finds, beside a normal crate whose test passes.
/// Run with `cargo test -- --ignored`.
#[test]
#[ignore = "builds and runs temporary crates"]
fn extension_crate_is_left_to_its_tool_and_a_normal_crate_is_still_tested() {
    let p = Project::new("ext-link");
    // No root manifest: the gate runs each nested crate as its own project.
    std::fs::remove_file(p.0.join("Cargo.toml")).unwrap();
    let normal = p.0.join("normal");
    std::fs::create_dir_all(normal.join("src")).unwrap();
    std::fs::write(normal.join("Cargo.toml"), "[package]\nname = \"normal\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(normal.join("src").join("lib.rs"), "#[cfg(test)]\nmod tests {\n    #[test]\n    fn ok() {\n        assert_eq!(1 + 1, 2);\n    }\n}\n").unwrap();
    let extension = |dir: &std::path::Path| {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"ext\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[package.metadata.fake]\nnapi = \"2\"\n").unwrap();
        std::fs::write(
            dir.join("src").join("lib.rs"),
            "extern \"C\" {\n    fn PyLong_FromLong(v: i64) -> *mut u8;\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn needs_python() {\n        assert!(!unsafe { super::PyLong_FromLong(std::hint::black_box(1)) }.is_null());\n    }\n}\n",
        )
        .unwrap();
    };
    let lock = |dir: &std::path::Path| {
        let o = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(dir).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    // A crate of neither tool: nested beside the normal one.
    let nested = p.0.join("ext");
    extension(&nested);
    lock(&normal);
    lock(&nested);
    let out = stdout(&run(&["gate", p.path(), "--skip", "fmt,clippy"]));
    assert!(out.contains("1 passed; 1 extension crate(s) left to their tool"), "the normal crate is still tested:\n{out}");
    assert!(out.contains("test it through its host (Python or Node)"), "{out}");
    assert!(!out.contains("FAIL  test "), "a link failure of an extension module is not a failure:\n{out}");
    // A fast-anything port on its own: `skip`, never `pass`, naming `fast-anything verify <id>`.
    let port = p.0.join(".fast").join("ports").join("demo");
    extension(&port);
    lock(&port);
    let out = stdout(&run(&["gate", port.to_str().unwrap(), "--skip", "fmt,clippy"]));
    assert!(out.contains("skip  test"), "{out}");
    // No `.fast/state.json` here: the folder name stands in for the id, and the text says so.
    assert!(out.contains("fast-anything -C ../../.. verify demo is the proof; the id is the port folder's name"), "{out}");
}

#[cfg(feature = "ast")]
fn port_sync_project(name: &str) -> Project {
    let p = Project::new(name);
    std::fs::create_dir_all(p.0.join("py")).unwrap();
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("py/app.py", "print(1)\n");
    git(&p.0, &["init", "-q"]);
    git(&p.0, &["add", "-A"]);
    git(&p.0, &["commit", "-q", "-m", "start"]);
    p
}

#[cfg(feature = "ast")]
const PORT_SYNC_ARGS: [&str; 4] = ["--original", "py/*", "--port", "src/*"];

#[test]
#[cfg(feature = "ast")]
fn original_change_without_port_change_fails() {
    let p = port_sync_project("port-sync-fail");
    p.write("py/app.py", "print(2)\n");
    let out = stdout(&p.gate(&PORT_SYNC_ARGS));
    assert!(out.contains("FAIL  port-sync"), "{out}");
    assert!(out.contains("py/app.py: changed without a change under gate.port"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn changing_both_passes() {
    let p = port_sync_project("port-sync-both");
    p.write("py/app.py", "print(2)\n");
    p.write("src/lib.rs", &format!("{CLEAN_LIB}// ported\n"));
    let out = stdout(&p.gate(&PORT_SYNC_ARGS));
    assert!(out.contains("pass  port-sync"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn exempt_commit_passes() {
    let p = port_sync_project("port-sync-exempt");
    p.write("py/app.py", "# note\nprint(1)\n");
    git(&p.0, &["add", "-A"]);
    git(&p.0, &["commit", "-q", "-m", "docs: comment", "-m", "Port-Sync-Exempt: comment-only change"]);
    let mut args = PORT_SYNC_ARGS.to_vec();
    args.extend(["--base", "HEAD~1"]);
    let out = stdout(&p.gate(&args));
    assert!(out.contains("pass  port-sync"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn uncommitted_original_change_explains_the_exemption() {
    let p = port_sync_project("port-sync-explain");
    p.write("py/app.py", "print(2)\n");
    let out = stdout(&p.gate(&PORT_SYNC_ARGS));
    assert!(out.contains("commit with a `Port-Sync-Exempt: <why>` trailer and rerun with --base"), "{out}");
}

/// The output has a check line (`<status>  <id> ...`) for `id`.
#[cfg(feature = "ast")]
fn has_check(out: &str, id: &str) -> bool {
    out.lines().any(|l| ["pass", "FAIL", "skip"].iter().any(|s| l.strip_prefix(s).is_some_and(|r| r.split_whitespace().next() == Some(id))))
}

#[test]
#[cfg(feature = "ast")]
fn a_one_sided_port_sync_config_fails() {
    let p = Project::new("port-sync-one-sided");
    p.write("src/lib.rs", CLEAN_LIB);
    for args in [["--original", "py/*"], ["--port", "src/*"]] {
        let out = stdout(&p.gate(&args));
        assert!(out.contains("FAIL  port-sync"), "{args:?}:\n{out}");
        assert!(out.contains("fix: set both gate.original and gate.port"), "{out}");
    }
    assert!(!has_check(&stdout(&p.gate(&[])), "port-sync"), "without either key there is no check");
}

#[test]
#[cfg(feature = "ast")]
fn fast_state_under_an_excluded_directory_is_not_read() {
    let p = Project::new("fast-excluded");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write(".rust-rails.toml", "schema_version = 1\n\n[scan]\nexclude = ['tests/fixtures/**']\n");
    std::fs::create_dir_all(p.0.join("tests/fixtures/app/.fast")).unwrap();
    p.write("tests/fixtures/app/.fast/state.json", "{broken");
    let out = stdout(&p.gate(&[]));
    assert!(!has_check(&out, "fast-anything-sync"), "an excluded fixture is not the repository's state:\n{out}");
    std::fs::create_dir_all(p.0.join("app/.fast")).unwrap();
    p.write("app/.fast/state.json", "{broken");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  fast-anything-sync") && out.contains("app/.fast/state.json: malformed"), "{out}");
}

/// fast-anything names a port's folder after its id with `:` replaced by `.`, and its commands
/// run in the project (`-C`), which here is not the gate root.
#[test]
#[cfg(feature = "ast")]
fn fast_anything_commands_name_the_real_id_and_the_project() {
    let p = Project::new("fast-real-id");
    for dir in ["rust/textkit-rs", "services/app/.fast"] {
        std::fs::create_dir_all(p.0.join(dir)).unwrap();
    }
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("rust/textkit-rs/Cargo.toml", "[package]\nname = \"textkit-rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    p.write(
        "rust/textkit-rs/rust-anything.json",
        "{\"schema\":\"rust-anything/bridge@1\",\"root\":\"../..\",\"crate_name\":\"textkit-rs\",\"language\":\"python\",\"exports\":[{\"name\":\"slugify\",\"file\":\"services/app/words.py\"}]}",
    );
    p.write("services/app/words.py", "# >>> rust-anything: textkit-rs is on.\n# <<< rust-anything: textkit-rs\ndef slugify(s):\n    return s.lower()\n");
    p.write(
        "services/app/.fast/state.json",
        "{\"version\":3,\"ports\":{\"words:slugify\":{\"id\":\"words:slugify\",\"file\":\"words.py\",\"module\":\"words\",\"func\":\"slugify\",\"ext\":\"x\",\"crate_dir\":\".fast/ports/words.slugify\",\"recorded\":3,\"calls_seen\":3,\"verify\":null,\"enabled\":true,\"sources\":[\"def slugify(s):\\n    return s.lower()\"]}}}",
    );
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("fix: keep one: fast-anything -C services/app disable words:slugify, or rust-anything disable rust/textkit-rs"), "{out}");
    assert!(!out.contains("cross-tool:"), "{out}");
    // Inside the bridge crate neither cross-tool check runs, and the gate says where they do.
    let bridge = p.0.join("rust/textkit-rs");
    let inside = stdout(&run(&["gate", bridge.to_str().unwrap(), "--skip", "fmt,clippy,test"]));
    assert!(!has_check(&inside, "port-overlap") && inside.contains("cross-tool: port-overlap and fast-anything-sync do not run inside a port crate"), "{inside}");
    p.write("services/app/words.py", "def slugify(s):\n    return s.upper()\n");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  fast-anything-sync"), "{out}");
    assert!(out.contains("fast-anything -C services/app port words:slugify") && out.contains("fast-anything -C services/app verify words:slugify"), "{out}");
}

/// A repository that ports `slugify` with rust-anything (bridge crate `rust/textkit-rs`)
/// and has fast-anything's state for the same function.
#[cfg(feature = "ast")]
fn two_tools(name: &str, ra_on: bool, fast_on: bool) -> Project {
    let p = Project::new(name);
    std::fs::create_dir_all(p.0.join("rust/textkit-rs")).unwrap();
    std::fs::create_dir_all(p.0.join("src/textkit")).unwrap();
    std::fs::create_dir_all(p.0.join(".fast")).unwrap();
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("rust/textkit-rs/Cargo.toml", "[package]\nname = \"textkit-rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    p.write(
        "rust/textkit-rs/rust-anything.json",
        "{\"schema\":\"rust-anything/bridge@1\",\"root\":\"../..\",\"crate_name\":\"textkit-rs\",\"language\":\"python\",\"exports\":[{\"name\":\"slugify\",\"file\":\"src/textkit/words.py\"}]}",
    );
    let block = if ra_on { "# >>> rust-anything: textkit-rs is on.\n# <<< rust-anything: textkit-rs\n" } else { "" };
    p.write("src/textkit/words.py", &format!("{block}def slugify(s):\n    return s.lower()\n"));
    p.write(
        ".fast/state.json",
        &format!(
            "{{\"version\":3,\"ports\":{{\"slugify\":{{\"id\":\"slugify\",\"file\":\"src/textkit/words.py\",\"module\":\"textkit.words\",\"func\":\"slugify\",\"ext\":\"x\",\"crate_dir\":\".fast/ports/slugify\",\"recorded\":3,\"calls_seen\":3,\"verify\":null,\"enabled\":{fast_on},\"sources\":[\"def slugify(s):\\n    return s.lower()\"]}}}}}}"
        ),
    );
    p
}

#[test]
#[cfg(feature = "ast")]
fn same_function_swapped_by_both_tools_fails() {
    let p = two_tools("overlap-both", true, true);
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  port-overlap"), "{out}");
    assert!(out.contains("rust/textkit-rs") && out.contains(".fast/ports/slugify"), "both crates are named:\n{out}");
    assert!(out.contains("keep one: fast-anything disable slugify, or rust-anything disable rust/textkit-rs"), "{out}");
    assert!(out.contains("pass  fast-anything-sync"), "the original still holds the recorded source:\n{out}");
}

#[test]
#[cfg(feature = "ast")]
fn moving_a_function_between_tools_passes_with_a_note() {
    let p = two_tools("overlap-move", false, true);
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("pass  port-overlap"), "{out}");
    assert!(out.contains("src/textkit/words.py:slugify ported by both; only fast-anything is enabled"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn edited_original_marks_the_fast_port_stale() {
    let p = two_tools("fast-stale", false, true);
    p.write("src/textkit/words.py", "def slugify(s):\n    return s.upper()\n");
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  fast-anything-sync"), "{out}");
    assert!(out.contains("fix: the original changed: fast-anything port slugify records it again; update the Rust, then fast-anything verify slugify"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn a_malformed_fast_state_fails_naming_the_file() {
    let p = two_tools("fast-malformed", false, true);
    p.write(".fast/state.json", "{broken");
    let out = stdout(&p.gate(&[]));
    assert!(out.contains("FAIL  fast-anything-sync"), "{out}");
    assert!(out.contains(".fast/state.json: malformed"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn repositories_without_the_tools_see_no_new_line() {
    let p = Project::new("no-tools");
    p.write("src/lib.rs", CLEAN_LIB);
    let out = stdout(&p.gate(&[]));
    assert!(!out.contains("port-overlap") && !out.contains("fast-anything-sync"), "{out}");
}

/// One repository, three tools: a normal crate this gate checks, a rust-anything bridge
/// crate and a fast-anything native port, each leaving its generated files to its own gate.
#[test]
#[cfg(feature = "ast")]
fn three_tools_in_one_repository() {
    let p = Project::new("three-tools");
    for dir in ["crates/core/src", "crates/core/tests", "rust/textkit-rs/src", ".fast/ports/fuzzy/src", "py"] {
        std::fs::create_dir_all(p.0.join(dir)).unwrap();
    }
    p.write("crates/core/Cargo.toml", "[package]\nname = \"core-demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    p.write("crates/core/src/lib.rs", "pub fn parse(s: &str) -> Result<u8, std::num::ParseIntError> {\n    s.parse()\n}\n");
    p.write("crates/core/tests/it.rs", "#[test]\nfn parses() {\n    assert_eq!(core_demo::parse(\"1\"), Ok(1));\n}\n");

    p.write("rust/textkit-rs/Cargo.toml", "[package]\nname = \"textkit-rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    p.write(
        "rust/textkit-rs/rust-anything.json",
        "{\"schema\":\"rust-anything/bridge@1\",\"root\":\"../..\",\"crate_name\":\"textkit-rs\",\"language\":\"python\",\"exports\":[{\"name\":\"slugify\",\"file\":\"py/words.py\"}]}",
    );
    p.write("rust/textkit-rs/src/lib.rs", "//! Python bindings: generated by rust-anything.\npub mod port;\nmod pyconv;\npub fn raw(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n");
    p.write("rust/textkit-rs/src/pyconv.rs", "//! Generated by rust-anything.\npub fn one(o: &[u8]) -> Result<u8, String> {\n    Ok(*o.first().expect(\"one entry\"))\n}\n");
    p.write("rust/textkit-rs/src/port.rs", "pub fn slugify(s: &str) -> String {\n    s.to_lowercase()\n}\n");

    p.write(".fast/ports/fuzzy/Cargo.toml", "[package]\nname = \"fuzzy-port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    p.write(".fast/ports/fuzzy/src/lib.rs", "//! Generated glue.\nmod port;\npub fn raw(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n");
    p.write(".fast/ports/fuzzy/src/port.rs", "pub fn fuzzy(a: &str, b: &str) -> bool {\n    a.eq_ignore_ascii_case(b)\n}\n");
    p.write("rust/RULES.md", "# Rust rules\n\n- keep trailing spaces in slugs\n");

    // rust-anything swaps `slugify`; fast-anything swaps `fuzzy`, a different function.
    p.write("py/words.py", "# >>> rust-anything: textkit-rs is on.\n# <<< rust-anything: textkit-rs\ndef slugify(s):\n    return s.lower()\n");
    p.write("py/fuzzy.py", "def fuzzy(a, b):\n    return a.lower() == b.lower()\n");
    let state = |extra: &str| {
        format!(
            "{{\"version\":3,\"ports\":{{\"fuzzy\":{{\"id\":\"fuzzy\",\"file\":\"py/fuzzy.py\",\"module\":\"fuzzy\",\"func\":\"fuzzy\",\"ext\":\"x\",\"crate_dir\":\".fast/ports/fuzzy\",\"recorded\":3,\"calls_seen\":3,\"verify\":null,\"enabled\":true,\"sources\":[\"def fuzzy(a, b):\\n    return a.lower() == b.lower()\"]}}{extra}}}}}"
        )
    };
    p.write(".fast/state.json", &state(""));

    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("gate: PASS"), "{out}");
    assert!(out.contains("(3 generated binding file(s) left to rust-anything gate and fast-anything verify)"), "{out}");
    assert!(out.contains("rules: 1 project rule(s) in rust/RULES.md; read them with `rust-guardrails rules` before editing"), "{out}");
    assert!(out.contains("pass  port-overlap"), "{out}");
    assert!(out.contains("pass  fast-anything-sync"), "{out}");

    // Now both tools swap `slugify`.
    let both = ",\"slugify\":{\"id\":\"slugify\",\"file\":\"py/words.py\",\"module\":\"words\",\"func\":\"slugify\",\"ext\":\"x\",\"crate_dir\":\".fast/ports/slugify\",\"recorded\":3,\"calls_seen\":3,\"verify\":null,\"enabled\":true,\"sources\":[\"def slugify(s):\\n    return s.lower()\"]}";
    p.write(".fast/state.json", &state(both));
    let o = p.gate(&[]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  port-overlap"), "{out}");
    assert!(out.contains("rust/textkit-rs") && out.contains(".fast/ports/slugify"), "{out}");
}

#[test]
#[cfg(feature = "ast")]
fn no_update_baseline_enforces_ratchet_without_writing() {
    let p = Project::new("no-update-baseline");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);

    // Passing run with --no-update-baseline must not create the baseline file.
    let o = p.gate(&["--no-update-baseline", "--format", "json"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(!p.baseline().exists(), "baseline should not be created");
    assert!(out.contains("\"written\":false"), "{out}");
    assert!(out.contains("unchanged (--no-update-baseline"), "{out}");

    // Establish a baseline normally, then add a test and run with --no-update-baseline:
    // the file must stay byte-identical.
    assert_eq!(p.gate(&[]).status.code(), Some(0));
    let before = std::fs::read_to_string(p.baseline()).unwrap();
    p.write("tests/it.rs", &format!("{TESTS}\n#[test]\nfn c() {{ assert_eq!(demo::parse(\"3\"), Ok(3)); }}\n"));
    let o = p.gate(&["--no-update-baseline"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("baseline: unchanged (--no-update-baseline"), "{out}");
    assert_eq!(std::fs::read_to_string(p.baseline()).unwrap(), before);

    // Dropping a test must still FAIL against the existing baseline.
    p.write("tests/it.rs", "#[test]\nfn a() {\n    assert_eq!(demo::parse(\"1\"), Ok(1));\n}\n");
    let o = p.gate(&["--no-update-baseline"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  test-count"), "{out}");
    assert_eq!(std::fs::read_to_string(p.baseline()).unwrap(), before);

    // Deleting the working-copy baseline while HEAD holds a committed baseline still enforces
    // the HEAD ratchet and does not recreate the working-copy file under --no-update-baseline.
    p.write("tests/it.rs", TESTS);
    for args in [&["init", "-q"][..], &["config", "user.email", "t@e"], &["config", "user.name", "t"], &["add", "."], &["commit", "-q", "-m", "base"]] {
        assert!(Command::new("git").arg("-C").arg(&p.0).args(args).status().unwrap().success());
    }
    std::fs::remove_file(p.baseline()).unwrap();
    let o = p.gate(&["--no-update-baseline"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(!p.baseline().exists(), "working-copy baseline must not be recreated");
    p.write("tests/it.rs", "#[test]\nfn a() {\n    assert_eq!(demo::parse(\"1\"), Ok(1));\n}\n");
    let o = p.gate(&["--no-update-baseline"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).contains("FAIL  test-count"));
}

#[test]
#[cfg(feature = "ast")]
fn renaming_outside_file_into_write_scope_still_fails() {
    let p = Project::new("rename-write-scope");
    p.write("src/lib.rs", CLEAN_LIB);
    p.write("tests/it.rs", TESTS);
    p.write("README.md", "# outside scope content that git would match as rename\n");
    for args in [&["init", "-q"][..], &["config", "user.email", "t@e"], &["config", "user.name", "t"], &["add", "."], &["commit", "-q", "-m", "init"]] {
        assert!(Command::new("git").arg("-C").arg(&p.0).args(args).status().unwrap().success());
    }
    assert!(Command::new("git").arg("-C").arg(&p.0).args(["mv", "README.md", "src/README.md"]).status().unwrap().success());
    let o = p.gate(&["--write-scope", "src/**", "--no-update-baseline"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("FAIL  write-scope"), "{out}");
    assert!(out.contains("README.md: outside gate.write_scope"), "{out}");
}
