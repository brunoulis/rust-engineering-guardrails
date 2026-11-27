//! Project rules: corrections the user made once, kept so every later change and agent
//! follows them. One `- rule` bullet per line in `<repo>/rust/RULES.md`, the same file and
//! format rust-anything uses, so a correction added with either tool reaches both.

use std::path::{Component, Path, PathBuf};

use crate::cli::Opts;
use crate::json::{self, obj, Value};

pub const FILE: &str = "rust/RULES.md";

const HEADER: &str = "# Rust rules\n\n\
Corrections from the user that every change must follow. Agents read them before writing code \
(`rust-guardrails rules .`); add one with `rust-guardrails rules . --add \"<rule>\"` or \
`rust-anything rules --add`. Only `- ` bullets are rules; other text is kept as written.\n\n";

/// The repository a folder stands for: a rust-anything bridge crate stands for the repository
/// of its original (`root` in its `rust-anything.json`), any other folder for itself.
pub fn repo_of(dir: &Path) -> PathBuf {
    if crate::scan::is_rust_anything_bridge(dir) {
        let root = std::fs::read_to_string(dir.join("rust-anything.json")).ok().and_then(|s| json::parse(&s).ok()).map(|v| v.str_of("root").to_string());
        if let Some(root) = root.filter(|r| !r.is_empty()) {
            return normalize(&dir.join(root));
        }
    }
    dir.to_path_buf()
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The rules of the repository, in file order; none when the file does not exist.
pub fn load(dir: &Path) -> Result<Vec<String>, String> {
    let file = repo_of(dir).join(FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    Ok(text.lines().filter_map(|l| l.trim_start().strip_prefix("- ")).map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect())
}

/// One line for `gate` and `report --format agent` when the repository has rules.
pub fn reminder(dir: &Path) -> Option<String> {
    let n = load(dir).ok()?.len();
    (n > 0).then(|| format!("rules: {n} project rule(s) in {FILE}; read them with `rust-guardrails rules` before editing"))
}

pub fn run(o: &Opts) -> Result<i32, String> {
    if !o.root.is_dir() {
        return Err(format!("root must be a directory: {}", o.root.display()));
    }
    let file = repo_of(&o.root).join(FILE);
    let mut rules = load(&o.root)?;
    let (mut added, mut skipped) = (Vec::new(), Vec::new());
    for rule in &o.add_rules {
        let rule = rule.split_whitespace().collect::<Vec<_>>().join(" ");
        if rule.is_empty() {
            return Err("--add needs the rule text".into());
        }
        if rules.contains(&rule) {
            skipped.push(rule);
        } else {
            rules.push(rule.clone());
            added.push(rule);
        }
    }
    if !added.is_empty() {
        let mut text = match std::fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HEADER.to_string(),
            Err(e) => return Err(format!("{}: {e}", file.display())),
        };
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for rule in &added {
            text.push_str(&format!("- {rule}\n"));
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        }
        std::fs::write(&file, text).map_err(|e| format!("write {}: {e}", file.display()))?;
    }
    let out = if o.format() == "json" {
        let strings = |v: &[String]| Value::Arr(v.iter().map(|s| s.as_str().into()).collect());
        obj([
            ("tool", "rust-guardrails-rules".into()),
            ("schema_version", 1usize.into()),
            ("file", file.to_string_lossy().replace('\\', "/").into()),
            ("rules", strings(&rules)),
            ("added", strings(&added)),
            ("skipped", strings(&skipped)),
        ])
        .to_json()
            + "\n"
    } else {
        let mut s = String::new();
        for rule in &added {
            s.push_str(&format!("added: {rule}\n"));
        }
        for rule in &skipped {
            s.push_str(&format!("already present: {rule}\n"));
        }
        if rules.is_empty() {
            s.push_str(&format!("no project rules ({} does not exist or has no `- ` bullets)\n", file.display()));
        } else {
            s.push_str(&format!("{} project rule(s) in {}; follow every one:\n", rules.len(), file.display()));
            for rule in &rules {
                s.push_str(&format!("- {rule}\n"));
            }
        }
        s
    };
    crate::emit(o, &out)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_crates_stand_for_their_original_repository() {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-rules-{}", std::process::id()));
        let krate = dir.join("rust").join("textkit-rs");
        std::fs::create_dir_all(&krate).unwrap();
        std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"textkit-rs\"\n").unwrap();
        std::fs::write(krate.join("rust-anything.json"), "{\"schema\":\"rust-anything/bridge@1\",\"root\":\"../..\"}").unwrap();
        assert_eq!(repo_of(&krate), normalize(&dir));
        std::fs::write(krate.join("rust-anything.json"), "{\"schema\":\"rust-anything/front-door@1\",\"root\":\"../..\"}").unwrap();
        assert_eq!(repo_of(&krate), krate);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
