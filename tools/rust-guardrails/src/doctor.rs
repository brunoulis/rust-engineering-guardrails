//! `doctor`: read-only environment and project readiness diagnostics.

use std::path::Path;
use std::process::Command;

use crate::analyzers::first_line;
use crate::cli::Opts;
use crate::json::{obj, Value};

struct DoctorCheck {
    id: &'static str,
    status: &'static str,
    detail: String,
}

impl DoctorCheck {
    fn new(id: &'static str, status: &'static str, detail: impl Into<String>) -> Self {
        DoctorCheck { id, status, detail: detail.into() }
    }
}

fn probe_tool(id: &'static str, cmd: &str, args: &[&str], missing_status: &'static str) -> DoctorCheck {
    match Command::new(cmd).args(args).output() {
        Ok(out) if out.status.success() => {
            let line = first_line(&String::from_utf8_lossy(&out.stdout));
            let line = if line.is_empty() { first_line(&String::from_utf8_lossy(&out.stderr)) } else { line };
            DoctorCheck::new(id, "ok", if line.is_empty() { "available".to_string() } else { line })
        }
        Ok(out) => {
            let line = first_line(&String::from_utf8_lossy(&out.stderr));
            DoctorCheck::new(id, missing_status, if line.is_empty() { format!("{cmd} exited non-zero") } else { line })
        }
        Err(_) => DoctorCheck::new(id, missing_status, format!("{cmd} not found on PATH")),
    }
}

fn check_git_work_tree(root: &Path) -> DoctorCheck {
    match Command::new("git").args(["-c", "core.fsmonitor=false"]).arg("-C").arg(root).args(["rev-parse", "--is-inside-work-tree"]).output() {
        Ok(out) if out.status.success() => DoctorCheck::new("git-repo", "ok", "inside Git work tree (--changed supported)"),
        Ok(_) => DoctorCheck::new("git-repo", "warn", "not a Git work tree (filesystem fallback; --changed unavailable)"),
        Err(_) => DoctorCheck::new("git-repo", "warn", "git unavailable (filesystem fallback)"),
    }
}

fn check_project_files(root: &Path) -> Vec<DoctorCheck> {
    let mut out = Vec::new();
    let manifest = root.join("Cargo.toml");
    if manifest.is_file() {
        let kind = match std::fs::read_to_string(&manifest) {
            Ok(s) if s.contains("[workspace]") && !s.contains("[package]") => "workspace manifest",
            Ok(s) if s.contains("[workspace]") => "package + workspace manifest",
            Ok(_) => "package manifest",
            Err(e) => return vec![DoctorCheck::new("manifest", "warn", format!("Cargo.toml unreadable: {e}"))],
        };
        out.push(DoctorCheck::new("manifest", "ok", format!("Cargo.toml ({kind})")));
    } else {
        out.push(DoctorCheck::new("manifest", "warn", "no Cargo.toml at root (nested discovery will be used)"));
    }
    let lock = root.join("Cargo.lock");
    out.push(if lock.is_file() {
        DoctorCheck::new("lockfile", "ok", "Cargo.lock present")
    } else {
        DoctorCheck::new("lockfile", "warn", "no Cargo.lock (metadata falls back to --no-deps)")
    });
    let config = root.join(".rust-rails.toml");
    out.push(if config.is_file() {
        match std::fs::read_to_string(&config).map_err(|e| e.to_string()).and_then(|s| crate::config::validate_toml(&s)) {
            Ok(()) => DoctorCheck::new("config", "ok", ".rust-rails.toml valid"),
            Err(e) => DoctorCheck::new("config", "fail", format!(".rust-rails.toml invalid: {e}")),
        }
    } else {
        DoctorCheck::new("config", "info", "no .rust-rails.toml (run `rust-guardrails init` to create one)")
    });
    let baseline = root.join(".rust-guardrails").join("gate-baseline.json");
    out.push(if baseline.is_file() {
        DoctorCheck::new("gate-baseline", "ok", ".rust-guardrails/gate-baseline.json present")
    } else {
        DoctorCheck::new("gate-baseline", "info", "no gate baseline yet (created on first passing `gate`)")
    });
    let rules_check = match crate::project_rules::load(root) {
        Ok(list) if !list.is_empty() => DoctorCheck::new("rules", "ok", format!("{} rule(s) in {}", list.len(), crate::project_rules::FILE)),
        Ok(_) => DoctorCheck::new("rules", "info", format!("no rules in {}", crate::project_rules::FILE)),
        Err(e) => DoctorCheck::new("rules", "warn", e),
    };
    out.push(rules_check);
    let target = root.join("target");
    out.push(DoctorCheck::new("target-dir", "info", if target.is_dir() { "target/ present" } else { "no target/ directory" }));
    out
}

pub fn run(o: &Opts) -> Result<i32, String> {
    if !o.root.is_dir() {
        return Err(format!("root must be a directory: {}", o.root.display()));
    }
    let mut checks = vec![
        DoctorCheck::new("auditor", "ok", format!("rust-guardrails {} (ast engine: {})", env!("CARGO_PKG_VERSION"), if crate::scan::ast_available() { "yes" } else { "no" })),
        probe_tool("rustc", "rustc", &["--version"], "warn"),
        probe_tool("cargo", "cargo", &["--version"], "warn"),
        probe_tool("clippy", "cargo", &["clippy", "--version"], "info"),
        probe_tool("git", "git", &["--version"], "warn"),
        probe_tool("ripgrep", "rg", &["--version"], "info"),
        check_git_work_tree(&o.root),
    ];
    checks.extend(check_project_files(&o.root));

    let out = if o.format() == "json" {
        let items = checks.iter().map(|c| obj([("id", c.id.into()), ("status", c.status.into()), ("detail", c.detail.as_str().into())])).collect();
        obj([
            ("tool", "rust-guardrails-doctor".into()),
            ("schema_version", 1usize.into()),
            ("root", o.root.to_string_lossy().replace('\\', "/").into()),
            ("checks", Value::Arr(items)),
        ])
        .to_json()
            + "\n"
    } else {
        let mut s = format!("rust-guardrails doctor {}\n", o.root.display());
        for c in &checks {
            s.push_str(&format!("{:<5} {:<14} {}\n", c.status, c.id, c.detail));
        }
        s
    };
    crate::emit(o, &out)?;
    Ok(0)
}
