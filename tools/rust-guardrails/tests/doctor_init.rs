#[path = "../src/json.rs"]
#[allow(dead_code)]
mod json;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let p = Self(std::env::temp_dir().join(format!("rust-guardrails-docinit-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))));
        std::fs::create_dir_all(&p.0).unwrap();
        p
    }
    fn write(&self, rel: &str, contents: &str) {
        let full = self.0.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, contents).unwrap();
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn doctor_reports_environment_and_flags_invalid_config() {
    let dir = TempDir::new();
    dir.write("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    dir.write("src/lib.rs", "pub fn ok() -> u8 { 1 }\n");
    dir.write(".rust-rails.toml", "not valid toml here\n");

    let out = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["doctor", dir.0.to_str().unwrap(), "--format", "json"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let doc = json::parse(std::str::from_utf8(&out.stdout).unwrap()).unwrap();
    assert_eq!(doc.str_of("tool"), "rust-guardrails-doctor");
    let checks = doc.get("checks").unwrap().as_array();
    assert!(checks.iter().any(|c| c.str_of("id") == "auditor" && c.str_of("status") == "ok"));
    assert!(checks.iter().any(|c| c.str_of("id") == "manifest" && c.str_of("status") == "ok"));
    assert!(checks.iter().any(|c| c.str_of("id") == "config" && c.str_of("status") == "fail"));

    let text = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["doctor", dir.0.to_str().unwrap()]).output().unwrap();
    assert!(text.status.success());
    assert!(String::from_utf8_lossy(&text.stdout).contains("rust-guardrails doctor"));
}

#[test]
fn init_creates_valid_config_supports_dry_run_force_and_infers_profile() {
    let dir = TempDir::new();
    dir.write("Cargo.toml", "[package]\nname = \"ffi_demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\nrust-version = \"1.80\"\n[lib]\ncrate-type = [\"cdylib\"]\n");
    dir.write("src/lib.rs", "pub fn ok() -> u8 { 1 }\n");
    std::fs::create_dir_all(dir.0.join("tests/fixtures")).unwrap();

    // --dry-run writes nothing.
    let dry = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["init", dir.0.to_str().unwrap(), "--dry-run", "--format", "json"]).output().unwrap();
    assert!(dry.status.success(), "{}", String::from_utf8_lossy(&dry.stderr));
    let dry_json = json::parse(std::str::from_utf8(&dry.stdout).unwrap()).unwrap();
    assert_eq!(dry_json.str_of("profile"), "ffi");
    assert_eq!(dry_json.get("written").unwrap().as_bool(), Some(false));
    assert!(!dir.0.join(".rust-rails.toml").exists());

    // Real write creates a valid config that `report` consumes immediately.
    let write = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["init", dir.0.to_str().unwrap()]).output().unwrap();
    assert!(write.status.success(), "{}", String::from_utf8_lossy(&write.stderr));
    let body = std::fs::read_to_string(dir.0.join(".rust-rails.toml")).unwrap();
    assert!(body.contains("profile = 'ffi'"));
    assert!(body.contains("msrv = '1.80'"));
    assert!(body.contains("'tests/fixtures/**'"));

    let rep = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["report", dir.0.to_str().unwrap(), "--no-metadata", "--format", "json"]).output().unwrap();
    assert!(rep.status.success(), "{}", String::from_utf8_lossy(&rep.stderr));

    // Refuses overwrite without --force.
    let dup = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["init", dir.0.to_str().unwrap()]).output().unwrap();
    assert_eq!(dup.status.code(), Some(2));

    // --force + explicit --profile overrides.
    let over = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args(["init", dir.0.to_str().unwrap(), "--force", "--profile", "library"]).output().unwrap();
    assert!(over.status.success(), "{}", String::from_utf8_lossy(&over.stderr));
    assert!(std::fs::read_to_string(dir.0.join(".rust-rails.toml")).unwrap().contains("profile = 'library'"));
}

#[test]
fn doctor_and_init_reject_non_directory_root() {
    let missing = std::env::temp_dir().join(format!("rust-guardrails-missing-root-{}", std::process::id()));
    for cmd in ["doctor", "init"] {
        let out = Command::new(env!("CARGO_BIN_EXE_rust-guardrails")).args([cmd, missing.to_str().unwrap()]).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains("root must be a directory"));
    }
}
