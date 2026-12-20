#[path = "../src/json.rs"]
#[allow(dead_code)]
mod json;

use std::process::Command;

#[test]
fn empty_source_scope_is_incomplete_and_cannot_write_baseline() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let baseline = dir.join("baseline.json");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["report", dir.to_str().unwrap(), "--no-metadata", "--format", "guardrails"]).output().unwrap();
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    let blocked = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args(["report", dir.to_str().unwrap(), "--no-metadata", "--write-baseline", baseline.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    assert!(!baseline.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_export_preserves_classification_and_reports_incomplete_analyzers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args(["report", root.to_str().unwrap(), "--no-metadata", "--with", "llvm-lines", "--llvm-lines-file", "missing-evidence.txt", "--format", "guardrails"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("schemaVersion"), "1.0.0");
    assert!(
        report.get("checks").unwrap().as_array().iter().any(|c| c.str_of("id") == "runtime-tests" && c.str_of("status") == "UNVERIFIED"),
        "target runtime verification was omitted"
    );
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    assert_eq!(report.path(&["scope", "complete"]).unwrap().as_bool(), Some(false));
    assert!(!report.path(&["scope", "omissions"]).unwrap().as_array().is_empty());
    assert!(report.get("checks").unwrap().as_array().iter().any(|c| c.str_of("id") == "llvm-lines" && c.str_of("status") == "FAIL"));
    let finding = report.get("findings").unwrap().as_array().iter().find(|f| f.str_of("originalSeverity") == "info").unwrap();
    assert_eq!(finding.str_of("severity"), "P3");
    assert!(matches!(finding.str_of("confidence"), "heuristic" | "syntactic"));
    assert_eq!(finding.str_of("disposition"), "REVIEW");
    for finding in report.get("findings").unwrap().as_array() {
        let mapped = match finding.str_of("originalSeverity") {
            "info" => "P3",
            "medium" => "P2",
            "high" => "P1",
            other => panic!("unexpected severity: {other}"),
        };
        assert_eq!(finding.str_of("severity"), mapped);
    }
}

#[test]
fn blocker_is_not_a_fabricated_critical_defect() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample");
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let before = dir.join("before.json");
    let after = dir.join("after.json");
    std::fs::write(&before, r#"{"results":[{"command":"work","mean":1,"stddev":0.01414213562373095,"times":[0.99,1.01]}]}"#).unwrap();
    std::fs::write(&after, r#"{"results":[{"command":"work","mean":2,"stddev":0.01414213562373095,"times":[1.99,2.01]}]}"#).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args([
            "report",
            root.to_str().unwrap(),
            "--no-metadata",
            "--hyperfine",
            before.to_str().unwrap(),
            after.to_str().unwrap(),
            "--max-regression",
            "5",
            "--format",
            "guardrails",
        ])
        .output()
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    let blocker = report.get("findings").unwrap().as_array().iter().find(|f| f.str_of("originalSeverity") == "blocker").unwrap();
    assert_eq!(blocker.get("severity"), Some(&json::Value::Null));
    assert_eq!(blocker.str_of("confidence"), "measured");
    assert_eq!(report.str_of("analysisStatus"), "COMPLETE");
}

#[test]
fn source_fallback_and_requested_missing_metadata_are_incomplete() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-fallback-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("broken.rs"), "fn broken( {").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["report", dir.to_str().unwrap(), "--format", "guardrails"]).output().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    assert!(report.get("checks").unwrap().as_array().iter().any(|c| c.str_of("id") == "metadata" && c.str_of("status") == "UNVERIFIED"));
    #[cfg(feature = "ast")]
    assert!(report.path(&["scope", "omissions"]).unwrap().as_array().iter().any(|o| o.str_of("path") == "broken.rs"));
}

#[test]
fn metadata_workspace_only_fallback_cannot_be_complete_or_write_baseline() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-metadata-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn value() -> u8 { 1 }").unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname='metadata-fallback'\nversion='0.1.0'\nedition='2021'\n[dependencies]\nmissing-verification-fixture-crate='=0.0.0'\n")
        .unwrap();
    let baseline = dir.join("baseline.json");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args(["report", dir.to_str().unwrap(), "--format", "guardrails", "--write-baseline", baseline.to_str().unwrap()])
        .output()
        .unwrap();
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    let baseline_written = baseline.exists();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    assert!(report.get("checks").unwrap().as_array().iter().any(|c| c.str_of("id") == "metadata" && c.str_of("status") == "UNVERIFIED"));
    assert!(!output.status.success());
    assert!(!baseline_written, "partial analysis must not establish accepted debt");
}

#[test]
fn unreadable_source_is_an_explicit_omission() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-read-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("not-utf8.rs"), [0xff, 0xfe]).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["report", dir.to_str().unwrap(), "--no-metadata", "--format", "guardrails"]).output().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(output.status.success());
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    assert_eq!(report.path(&["scope", "filesInspected"]).unwrap().as_f64(), Some(0.0));
    assert!(report.path(&["scope", "omissions"]).unwrap().as_array().iter().any(|o| o.str_of("path") == "not-utf8.rs"));
}

#[test]
#[ignore = "builds a temporary project with cargo clippy"]
fn compiler_blocker_remains_compiler_evidence_with_unknown_shared_severity() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-compiler-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn broken() { missing_function(); }").unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname='compiler-fixture'\nversion='0.1.0'\nedition='2021'\n").unwrap();
    let lock = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(&dir).output().unwrap();
    assert!(lock.status.success());
    let output = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args(["report", dir.to_str().unwrap(), "--no-metadata", "--with", "clippy", "--fail-on", "blocker", "--format", "guardrails"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    let compiler = report.get("findings").unwrap().as_array().iter().find(|f| f.str_of("originalSeverity") == "blocker").unwrap();
    assert_eq!(compiler.str_of("confidence"), "compiler");
    assert_eq!(compiler.get("severity"), Some(&json::Value::Null));
}

#[test]
fn incremental_changed_scope_is_incomplete_and_cannot_write_baseline() {
    let dir = std::env::temp_dir().join(format!("rust-guardrails-export-changed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let init = Command::new("git").args(["-C", dir.to_str().unwrap(), "init", "--quiet"]).output().unwrap();
    assert!(init.status.success());
    let _ = Command::new("git").args(["-C", dir.to_str().unwrap(), "config", "user.email", "t@example.com"]).output().unwrap();
    let _ = Command::new("git").args(["-C", dir.to_str().unwrap(), "config", "user.name", "T"]).output().unwrap();
    std::fs::write(dir.join("lib.rs"), "pub fn v() -> u8 { 1 }\n").unwrap();
    let _ = Command::new("git").args(["-C", dir.to_str().unwrap(), "add", "."]).output().unwrap();
    let _ = Command::new("git").args(["-C", dir.to_str().unwrap(), "commit", "-m", "init", "--quiet"]).output().unwrap();
    std::fs::write(dir.join("lib.rs"), "pub fn v() -> u8 { 2 }\n").unwrap();

    let output =
        Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["report", dir.to_str().unwrap(), "--no-metadata", "--changed", "--format", "guardrails"]).output().unwrap();
    let baseline = dir.join("baseline.json");
    let blocked = Command::new(env!("CARGO_BIN_EXE_rust-guardrails"))
        .args(["report", dir.to_str().unwrap(), "--no-metadata", "--changed", "--write-baseline", baseline.to_str().unwrap()])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.str_of("analysisStatus"), "INCOMPLETE");
    assert_eq!(report.path(&["scope", "complete"]).unwrap().as_bool(), Some(false));
    assert!(report.path(&["scope", "omissions"]).unwrap().as_array().iter().any(|o| o.str_of("reason").contains("--changed")));
    assert_eq!(blocked.status.code(), Some(2));
}
