//! Shared source/manifest inventory. Git is an optional, read-only source selector;
//! filesystem discovery remains available without Git and through --include-ignored.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::glob;

const ALWAYS_SKIP: &[&str] = &[".git", ".hg", ".svn", "node_modules", ".venv", "venv", ".next", ".idea", ".vscode", ".cache", "__pycache__"];

pub struct Inventory {
    pub files: Vec<PathBuf>,
    pub dirs_skipped: Vec<String>,
    pub note: String,
}

pub fn selected_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "rs") || path.file_name().is_some_and(|n| n == "Cargo.toml")
}

fn key(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

fn git_files(root: &Path, wanted: &dyn Fn(&Path) -> bool) -> Option<BTreeSet<String>> {
    let output = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--cached", "--others", "--exclude-standard", "-z", "--", "."])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let names = String::from_utf8(output.stdout).ok()?;
    let mut selected = BTreeSet::new();
    for name in names.split('\0').filter(|n| !n.is_empty()) {
        // Git paths are root-relative; never let inventory paths escape the root.
        let p = Path::new(name);
        if !p.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        if wanted(p) {
            selected.insert(key(&name.replace('\\', "/")));
        }
    }
    Some(selected)
}

pub fn key_of(path: &str) -> String {
    key(path)
}

/// Files changed against `base` (staged, unstaged, renamed, or untracked non-ignored),
/// normalized relative to `root`. Fails cleanly outside a Git work tree or for an invalid ref.
/// An unborn `HEAD` (fresh `git init` with no commits) falls back to staged + untracked files.
pub fn changed_files(root: &Path, base: &str) -> Result<BTreeSet<String>, String> {
    let probe = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map_err(|e| format!("cannot run git for --changed: {e}"))?;
    if !probe.status.success() {
        return Err(format!("--changed requires a Git work tree: {}", crate::analyzers::first_line(&String::from_utf8_lossy(&probe.stderr))));
    }

    let rev_ok = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "--quiet", base])
        .output()
        .map_err(|e| format!("cannot run git for --changed: {e}"))?
        .status
        .success();

    let mut changed = BTreeSet::new();
    let collect = |args: &[&str], out: &mut BTreeSet<String>| -> Result<(), String> {
        let output = Command::new("git").args(["-c", "core.fsmonitor=false"]).arg("-C").arg(root).args(args).output().map_err(|e| format!("cannot run git for --changed: {e}"))?;
        if !output.status.success() {
            return Err(format!("git {}: {}", args.join(" "), crate::analyzers::first_line(&String::from_utf8_lossy(&output.stderr))));
        }
        let names = String::from_utf8(output.stdout).map_err(|_| "git output contained non-UTF-8 path".to_string())?;
        for name in names.split('\0').filter(|n| !n.is_empty()) {
            let norm = name.replace('\\', "/");
            if !Path::new(&norm).components().all(|c| matches!(c, Component::Normal(_))) {
                return Err(format!("git path escapes root: {norm}"));
            }
            out.insert(key(&norm));
        }
        Ok(())
    };

    if rev_ok {
        collect(&["diff", "--name-only", "--relative", "-z", base, "--"], &mut changed)?;
    } else if base == "HEAD" {
        // Fresh repository with no commits yet: include staged files alongside untracked files.
        collect(&["ls-files", "--cached", "-z", "--", "."], &mut changed)?;
    } else {
        return Err(format!("invalid --changed-base revision: {base}"));
    }
    collect(&["ls-files", "--others", "--exclude-standard", "-z", "--", "."], &mut changed)?;
    Ok(changed)
}

pub fn discover(root: &Path, exclude: &[String], include_ignored: bool) -> Result<Inventory, String> {
    discover_matching(root, exclude, include_ignored, &selected_file)
}

/// The same inventory rules (Git selection, caches, child repositories) for other files,
/// such as the fixtures and snapshots `gate` protects.
pub fn discover_matching(root: &Path, exclude: &[String], include_ignored: bool, wanted: &dyn Fn(&Path) -> bool) -> Result<Inventory, String> {
    let selected = if include_ignored { None } else { git_files(root, wanted) };
    let note = if include_ignored {
        "filesystem inventory (--include-ignored); child repositories and caches remain excluded"
    } else if selected.is_some() {
        "Git source inventory: tracked and non-ignored untracked files; ignored files excluded"
    } else {
        "filesystem inventory: Git selection unavailable or root is not a Git repository; ignored files may be included"
    };
    let mut inventory = Inventory { files: Vec::new(), dirs_skipped: Vec::new(), note: note.into() };
    gather(root, root, exclude, selected.as_ref(), wanted, &mut inventory)?;
    Ok(inventory)
}

/// This skill installed inside the audited project: its bundled auditor is not project code.
pub fn is_own_skill(dir: &Path) -> bool {
    dir.join("SKILL.md").is_file() && dir.join("tools/rust-guardrails/Cargo.toml").is_file()
}

fn skip_dir(dir: &Path, name: &str) -> bool {
    ALWAYS_SKIP.contains(&name)
        || is_own_skill(dir)
        || dir.join("CACHEDIR.TAG").is_file()
        || (name == "target" && dir.parent().is_some_and(|p| p.join("Cargo.toml").is_file()))
        || dir.join(".git").exists()
        || matches!(name, ".worktrees")
}

fn gather(root: &Path, here: &Path, exclude: &[String], selected: Option<&BTreeSet<String>>, wanted: &dyn Fn(&Path) -> bool, out: &mut Inventory) -> Result<(), String> {
    let mut entries = fs::read_dir(here).map_err(|e| format!("{}: {e}", here.display()))?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_symlink() {
            continue;
        }
        let path = entry.path();
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        if ty.is_dir() {
            let prefix = format!("{rel}/");
            // Only prune globs whose trailing star necessarily excludes descendants.
            let excluded = exclude.iter().any(|p| p.ends_with('*') && glob::matches(p, &prefix));
            let outside_git = selected.is_some_and(|files| {
                let prefix = key(&prefix);
                !files.range(prefix.clone()..).next().is_some_and(|f| f.starts_with(&prefix))
            });
            // Worktree stores are generated data even without a usable Git inventory.
            let tool_worktrees = here.file_name().is_some_and(|n| n == ".claude" || n == ".codex") && entry.file_name() == "worktrees";
            if skip_dir(&path, &entry.file_name().to_string_lossy()) || excluded || outside_git || tool_worktrees {
                out.dirs_skipped.push(rel);
            } else {
                gather(root, &path, exclude, selected, wanted, out)?;
            }
        } else if ty.is_file() && wanted(&path) && !glob::any(exclude, &rel) && selected.is_none_or(|files| files.contains(&key(&rel))) {
            out.files.push(path);
        }
    }
    Ok(())
}
