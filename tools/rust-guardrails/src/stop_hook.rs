//! `stop-hook`: a Claude Code `Stop` hook. When Rust files changed and the last `gate` did
//! not pass on exactly this source, it asks Claude once to run it.
//!
//! It only reads Git and the gate's own history: it never builds, tests or runs project
//! code. It exits 0, or 1 for its own errors; never 2, which Claude Code reads as "block".

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::gate::{self, LastRun};
use crate::json::{self, obj, Value};
use crate::scope;

/// Files named in the message; the rest are counted.
const SHOWN: usize = 3;

pub fn run(args: &[String]) -> i32 {
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => respond(),
        ["--settings"] => settings(),
        _ => Err("usage: rust-guardrails stop-hook [--settings] (reads the hook input from stdin)".into()),
    };
    match result {
        Ok(Some(out)) => {
            println!("{out}");
            0
        }
        Ok(None) => 0,
        Err(e) => {
            eprintln!("rust-guardrails stop-hook: {e}");
            1
        }
    }
}

/// The settings fragment that registers this binary, with its own absolute path.
fn settings() -> Result<Option<String>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this binary: {e}"))?;
    let hook = obj([
        ("type", "command".into()),
        ("command", exe.to_string_lossy().replace('\\', "/").into()),
        ("args", Value::Arr(vec!["stop-hook".into()])),
        ("timeout", 30usize.into()),
    ]);
    let group = obj([("hooks", Value::Arr(vec![hook]))]);
    Ok(Some(obj([("hooks", obj([("Stop", Value::Arr(vec![group]))]))]).to_json()))
}

fn respond() -> Result<Option<String>, String> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).map_err(|e| format!("cannot read the hook input: {e}"))?;
    let input = json::parse(&input).map_err(|e| format!("invalid hook input: {e}"))?;
    // Already continuing because of a Stop hook, planning, or paused until background work ends.
    let continuing = input.get("stop_hook_active").and_then(Value::as_bool) == Some(true);
    let waiting = input.get("background_tasks").is_some_and(|t| !t.as_array().is_empty());
    if continuing || waiting || input.str_of("permission_mode") == "plan" {
        return Ok(None);
    }
    // `cwd` follows Claude into a worktree; CLAUDE_PROJECT_DIR stays where the session began.
    let project = std::env::var("CLAUDE_PROJECT_DIR").unwrap_or_default();
    let Some(top) = [input.str_of("cwd"), &project].into_iter().filter(|d| !d.is_empty()).find_map(work_tree) else { return Ok(None) };
    Ok(reason(&top)?.map(|r| obj([("decision", "block".into()), ("reason", r.into())]).to_json()))
}

fn work_tree(dir: &str) -> Option<PathBuf> {
    let out = Command::new("git").args(["-c", "core.fsmonitor=false", "-C", dir, "rev-parse", "--show-toplevel"]).output().ok()?;
    let top = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !top.trim().is_empty()).then(|| PathBuf::from(top.trim()))
}

/// Why Claude should not stop yet, or `None`.
fn reason(top: &Path) -> Result<Option<String>, String> {
    let mut pending = Vec::new();
    let mut crates = BTreeSet::new();
    let mut last = None;
    for file in scope::changed_files(top, "HEAD")? {
        let path = top.join(&file);
        let dirs: Vec<&Path> = path.ancestors().skip(1).take_while(|d| d.starts_with(top)).collect();
        if !scope::selected_file(&path) || dirs.iter().any(|d| scope::is_own_skill(d)) {
            continue;
        }
        // The outermost package or workspace; loose `.rs` files have nothing to gate.
        let Some(root) = dirs.iter().rev().find(|d| d.join("Cargo.toml").is_file()) else { continue };
        let runs: Vec<LastRun> = dirs.iter().filter_map(|d| gate::last_run(d)).collect();
        if runs.iter().any(|r| r.stalled) {
            return Ok(None);
        }
        if runs.iter().any(LastRun::is_full_pass) {
            continue;
        }
        last = last.or(runs.into_iter().next());
        crates.insert(root.to_path_buf());
        pending.push(file);
    }
    if pending.is_empty() || !gate::ask_once(top) {
        return Ok(None);
    }
    let more = pending.len().saturating_sub(SHOWN);
    let files = pending[..pending.len() - more].join(", ") + &if more > 0 { format!(" and {more} more") } else { String::new() };
    let state = match last {
        Some(r) => format!("the last gate on this source reported `{}`", r.verdict),
        None => "no gate has run on this source".into(),
    };
    let exe = std::env::current_exe().map_or_else(|_| "rust-guardrails".into(), |p| p.to_string_lossy().replace('\\', "/"));
    let commands: Vec<String> = crates.iter().map(|c| format!("\"{exe}\" gate \"{}\"", c.to_string_lossy().replace('\\', "/"))).collect();
    Ok(Some(format!(
        "Rust files changed ({files}) and {state}. If you made these changes, run {} and fix what it reports, or tell the user what still fails. If you did not (the user's own edits, a read-only audit) or the user asked not to run it, say so in one line and stop.",
        commands.join(" and ")
    )))
}
