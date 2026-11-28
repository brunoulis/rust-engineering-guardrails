//! State of the two porting tools that can share a repository with this skill:
//! rust-anything (`rust-anything.json` in a bridge crate) and fast-anything
//! (`.fast/state.json`). Both only read here, never written. A function has one owner: two
//! enabled swaps of the same original function stack up, and a fast-anything port whose
//! recorded source is gone from the original may be stale.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::{Check, Status};
use crate::analyzers::relativize;
use crate::json::{self, Value};
use crate::{glob, scan};

const RUST_ANYTHING: &str = "rust-anything";
const FAST_ANYTHING: &str = "fast-anything";
/// Directories `.fast` is not looked for in: build outputs, VCS data and dependency caches.
const NOT_WALKED: &[&str] = &[".git", "target", "node_modules", ".venv", "venv"];
/// Said when a port's id could not be read from `.fast/state.json`.
const FOLDER_ID: &str = "the id is the port folder's name: no .fast/state.json entry names this crate";

/// A function one of the porting tools moved to Rust.
#[derive(Debug, Clone)]
pub struct PortedFn {
    pub tool: &'static str,
    /// The original file, relative to the gate root with `/` separators.
    pub file: String,
    pub func: String,
    /// The Rust crate holding the port, in the same form.
    pub crate_dir: String,
    /// The fast-anything port id, or the rust-anything crate name.
    pub id: String,
    /// The command, typed at the gate root, that switches this port off.
    pub disable: String,
    pub enabled: bool,
    /// The original could not be read, so `enabled` is not known (rust-anything only).
    pub unreadable: bool,
}

/// One port as `.fast/state.json` records it.
#[derive(Debug, PartialEq)]
struct RawPort {
    id: String,
    file: String,
    func: String,
    crate_dir: String,
    enabled: bool,
    sources: Vec<String>,
}

/// A fast-anything port with its original resolved against the gate root.
struct FastPort {
    ported: PortedFn,
    /// The folder fast-anything runs in: the parent of `.fast`.
    project: PathBuf,
    original: PathBuf,
    sources: Vec<String>,
}

fn rel_to_root(root: &Path, path: &Path) -> String {
    relativize(root, &path.to_string_lossy()).unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"))
}

/// `dir` as typed at the gate root: empty for the root itself, `../..` when the root is inside it.
fn dir_from_root(root: &Path, dir: &Path) -> String {
    if let Some(rel) = relativize(root, &dir.to_string_lossy()) {
        return rel;
    }
    match (root.canonicalize(), dir.canonicalize()) {
        (Ok(r), Ok(d)) => match r.strip_prefix(&d) {
            Ok(up) => vec![".."; up.components().count()].join("/"),
            Err(_) => d.to_string_lossy().replace('\\', "/"),
        },
        _ => dir.to_string_lossy().replace('\\', "/"),
    }
}

/// `fast-anything <args>` as typed at the gate root: with `-C <project>` when the project
/// fast-anything works in is not the root.
fn fast_cmd(root: &Path, project: &Path, args: &str) -> String {
    match dir_from_root(root, project) {
        dir if dir.is_empty() => format!("fast-anything {args}"),
        dir => format!("fast-anything -C {dir} {args}"),
    }
}

/// `fast-anything <cmd> <id>` for the port crate in `port_dir` (`<project>/.fast/ports/<folder>`),
/// as typed at the gate root, and a note when the id is a guess. The id is the port whose
/// `crate_dir` in the project's `.fast/state.json` is that folder: fast-anything names the
/// folder after the id with `:`, `/` and `\` turned into `.`, so the folder name is not always
/// the id. Without such an entry the folder name stands in.
pub fn fast_port_command(root: &Path, port_dir: &Path, cmd: &str) -> (String, Option<&'static str>) {
    let port_dir = port_dir.canonicalize().unwrap_or_else(|_| port_dir.to_path_buf());
    let folder = port_dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let Some(project) = port_dir.parent().and_then(Path::parent).and_then(Path::parent) else { return (format!("fast-anything {cmd} {folder}"), Some(FOLDER_ID)) };
    let id = std::fs::read_to_string(project.join(".fast").join("state.json"))
        .ok()
        .and_then(|t| parse_state(&t).ok())
        .and_then(|ports| ports.into_iter().find(|p| p.crate_dir.rsplit(['/', '\\']).next() == Some(folder.as_str())))
        .map(|p| p.id);
    match id {
        Some(id) => (fast_cmd(root, project, &format!("{cmd} {id}")), None),
        None => (fast_cmd(root, project, &format!("{cmd} {folder}")), Some(FOLDER_ID)),
    }
}

// ---------------------------------------------------------------- rust-anything

/// The names a rust-anything block swaps, or `None` when its format lists none. A partial
/// enable (`enable --only` / `--partial`) swaps a subset, and exports that are not plain
/// function declarations are never swapped, so the block's list is what counts: Python's
/// `globals().update({name: ... for name in ["f", ...]})`, JavaScript and TypeScript's
/// `if (<var>) { f = <var>.f; ... }`. A PowerShell block dot-sources the whole wrapper and lists
/// no name (rust-anything refuses a partial PowerShell enable), so every export counts as swapped.
fn swapped_names<'a>(block: &[&'a str]) -> Option<BTreeSet<&'a str>> {
    let mut names: Option<BTreeSet<&str>> = None;
    for line in block {
        if let Some((_, list)) = line.split_once("for name in [").filter(|_| line.contains("globals().update(")) {
            let list = list.split(']').next().unwrap_or_default();
            names.get_or_insert_with(BTreeSet::new).extend(list.split(',').map(|n| n.trim().trim_matches('"')).filter(|n| !n.is_empty()));
        } else if let Some(rest) = line.trim_start().strip_prefix("if (__rustAnything_") {
            let body = rest.split_once('{').and_then(|(_, b)| b.rsplit_once('}')).map_or("", |(b, _)| b);
            let set = names.get_or_insert_with(BTreeSet::new);
            for assign in body.split(';') {
                if let Some((lhs, rhs)) = assign.trim().split_once(" = ") {
                    if rhs.strip_suffix(lhs).is_some_and(|var| var.ends_with('.')) {
                        set.insert(lhs);
                    }
                }
            }
        }
    }
    names
}

/// Whether unit `crate_name`'s block in `text` swaps `name`. The block runs from its
/// `>>> rust-anything: <crate_name> is on.` line to its `<<< rust-anything: <crate_name>` line
/// (marker format of rust-anything's `src/enable.rs`), or to the end of the file when the end
/// line is missing: the code is there and runs.
fn swaps(text: &str, crate_name: &str, name: &str) -> bool {
    let (start, end) = (format!(">>> rust-anything: {crate_name} is on."), format!("<<< rust-anything: {crate_name}"));
    let mut lines = text.lines().skip_while(|l| !l.contains(&start));
    if lines.next().is_none() {
        return false;
    }
    let block: Vec<&str> = lines.take_while(|l| !l.trim_end().ends_with(&end)).collect();
    swapped_names(&block).is_none_or(|names| names.contains(name))
}

/// The functions each bridge crate among `manifests` (selected `Cargo.toml` paths) exports,
/// from its `rust-anything.json`, and a message naming each manifest that cannot be used. An
/// export is enabled when its own unit's block in the original swaps it.
pub fn rust_anything_ports(root: &Path, manifests: &[PathBuf]) -> (Vec<PortedFn>, Vec<String>) {
    let dirs: BTreeSet<&Path> = manifests.iter().filter_map(|m| m.parent()).collect();
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for dir in dirs.into_iter().filter(|d| scan::is_rust_anything_bridge(d)) {
        let path = dir.join("rust-anything.json");
        let shown = rel_to_root(root, &path);
        let manifest = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| json::parse(&t)) {
            Ok(m) => m,
            Err(e) => {
                problems.push(format!("{shown}: cannot be read: {e}"));
                continue;
            }
        };
        // rust-anything requires the key; its blocks are named after it, so nothing else identifies them.
        let crate_name = manifest.str_of("crate_name");
        if crate_name.is_empty() {
            problems.push(format!("{shown}: malformed: no `crate_name`, so whether its functions are enabled is unknown"));
            continue;
        }
        let repo = crate::project_rules::repo_of(dir);
        let crate_dir = rel_to_root(root, dir);
        for export in manifest.get("exports").map_or(&[][..], Value::as_array) {
            let (file, name) = (export.str_of("file"), export.str_of("name"));
            if file.is_empty() || name.is_empty() {
                continue;
            }
            let original = repo.join(file.replace('\\', "/"));
            let text = std::fs::read_to_string(&original);
            out.push(PortedFn {
                tool: RUST_ANYTHING,
                file: rel_to_root(root, &original),
                func: name.to_string(),
                crate_dir: crate_dir.clone(),
                id: crate_name.to_string(),
                disable: format!("rust-anything disable {crate_dir}"),
                enabled: text.as_ref().is_ok_and(|t| swaps(t, crate_name, name)),
                unreadable: text.is_err(),
            });
        }
    }
    (out, problems)
}

// ---------------------------------------------------------------- fast-anything

/// The ports of one `state.json`. The text must be an object; `ports` may be absent (a project
/// with no port yet), but a port without `file`, `func` or `enabled` is malformed.
fn parse_state(text: &str) -> Result<Vec<RawPort>, String> {
    let value = json::parse(text)?;
    if !matches!(value, Value::Obj(_)) {
        return Err("not a JSON object".into());
    }
    let entries = match value.get("ports") {
        None | Some(Value::Null) => return Ok(vec![]),
        Some(Value::Obj(entries)) => entries,
        Some(_) => return Err("`ports` is not an object".into()),
    };
    let mut out = Vec::new();
    for (key, port) in entries {
        let text_of = |name: &str| port.get(name).and_then(Value::as_str).filter(|s| !s.is_empty());
        let (Some(file), Some(func), Some(enabled)) = (text_of("file"), text_of("func"), port.get("enabled").and_then(Value::as_bool)) else {
            return Err(format!("port `{key}` needs `file`, `func` and `enabled`"));
        };
        out.push(RawPort {
            id: text_of("id").unwrap_or(key).to_string(),
            file: file.to_string(),
            // A qualified name (`Class.method`, `Class#method`, `pkg::f`) stands for its last segment.
            func: func.rsplit(['.', ':', '#']).next().unwrap_or(func).to_string(),
            crate_dir: text_of("crate_dir").unwrap_or_default().to_string(),
            enabled,
            // Absent in state files from before fast-anything recorded sources: nothing to compare.
            sources: port.get("sources").map_or(&[][..], Value::as_array).iter().filter_map(Value::as_str).map(str::to_string).collect(),
        });
    }
    Ok(out)
}

/// Every directory named `.fast` under `root` outside the scope's excluded paths (`exclude`,
/// as the source scan prunes them). `.fast/` is partly Git-ignored, so the Git inventory cannot
/// be used to find `state.json`.
fn fast_dirs(root: &Path, exclude: &[String]) -> Vec<PathBuf> {
    let excluded = |path: &Path| {
        let prefix = format!("{}/", path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/"));
        exclude.iter().any(|p| p.ends_with('*') && glob::matches(p, &prefix))
    };
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            // `file_type` does not follow symbolic links: a link cannot lead the walk out of the root.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) || excluded(&entry.path()) {
                continue;
            }
            let name = entry.file_name();
            if name == ".fast" {
                found.push(entry.path());
            } else if !NOT_WALKED.iter().any(|n| name == *n) {
                pending.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// The ports of every `.fast/state.json` under `root` outside `exclude`, and a message naming
/// each state file that could not be read or understood.
fn read_fast(root: &Path, exclude: &[String]) -> (Vec<FastPort>, Vec<String>) {
    let (mut ports, mut problems) = (Vec::new(), Vec::new());
    for fast in fast_dirs(root, exclude) {
        let state = fast.join("state.json");
        let Some(project) = fast.parent() else { continue };
        let shown = rel_to_root(root, &state);
        if glob::any(exclude, &shown) {
            continue;
        }
        let text = match std::fs::read_to_string(&state) {
            Ok(t) => t,
            // A `.fast` folder without a state file belongs to no port yet.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                problems.push(format!("{shown}: cannot be read: {e}"));
                continue;
            }
        };
        match parse_state(&text) {
            Err(e) => problems.push(format!("{shown}: malformed: {e}")),
            Ok(raw) => {
                for p in raw {
                    let original = project.join(p.file.replace('\\', "/"));
                    let crate_dir = if p.crate_dir.is_empty() { String::new() } else { rel_to_root(root, &project.join(p.crate_dir.replace('\\', "/"))) };
                    ports.push(FastPort {
                        ported: PortedFn {
                            tool: FAST_ANYTHING,
                            file: rel_to_root(root, &original),
                            func: p.func,
                            crate_dir,
                            disable: fast_cmd(root, project, &format!("disable {}", p.id)),
                            id: p.id,
                            enabled: p.enabled,
                            unreadable: false,
                        },
                        project: project.to_path_buf(),
                        original,
                        sources: p.sources,
                    });
                }
            }
        }
    }
    (ports, problems)
}

// Mirrors fast-anything's own staleness test: `Ctx::stale` and `found()` in its
// `src/state.rs`. Keep them in step, or this check reports staleness fast-anything does not
// (an enabled Java, Go, C#, C, PHP, Kotlin or Node port has its own block in the original).

/// The forms a source may take in the file: as recorded, or with const and let swapped (a Node
/// port switches its function's const to let while enabled).
fn forms(source: &str) -> [String; 3] {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source).replace("\r\n", "\n");
    [source.replacen("const ", "let ", 1), source.replacen("let ", "const ", 1), source]
}

/// The file without fast-anything's own marked blocks: an enabled port puts one inside the
/// function's body, and that is not a change to the original.
fn without_blocks(text: &str) -> String {
    let text = without_inline(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        if !inside && line.contains(">>> fast-anything: ") {
            inside = true;
        }
        if !inside {
            out.push_str(line);
        }
        if inside && line.contains("<<< fast-anything: ") {
            inside = false;
        }
    }
    out
}

/// The text without the blocks fast-anything puts inside a line (` /* // >>> fast-anything: id >>> */ ...
/// /* // <<< fast-anything: id <<< */`, after a Kotlin expression body's `=`).
fn without_inline(text: &str) -> String {
    let (begin, end) = (" /* // >>> fast-anything: ", " <<< */");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(b) = rest.find(begin) {
        let line_end = rest[b..].find('\n').map_or(rest.len(), |n| b + n);
        let close = rest[b..line_end].find("/* // <<< fast-anything: ").and_then(|c| rest[b + c..line_end].find(end).map(|e| b + c + e + end.len()));
        let Some(close) = close else { break };
        out.push_str(&rest[..b]);
        rest = &rest[close..];
    }
    out.push_str(rest);
    out
}

/// The source appears in the file as whole lines.
fn found(text: &str, source: &str) -> bool {
    let text = format!("\n{}\n", without_blocks(text).replace("\r\n", "\n"));
    forms(source).iter().any(|s| text.contains(&format!("\n{}\n", s.trim_end_matches('\n'))))
}

/// `None` without fast-anything state. A port is stale when one of its recorded sources is no
/// longer in its original. Only an enabled stale port fails: fast-anything refuses to enable a
/// stale port and warns only about enabled ones, so a disabled one is named and not in use.
/// Unlike fast-anything, which calls a port current when its original cannot be read, that
/// fails here: nothing was compared.
fn stale_fast_ports(root: &Path, ports: &[FastPort], mut problems: Vec<String>) -> Option<Check> {
    if ports.is_empty() && problems.is_empty() {
        return None;
    }
    let (mut stale, mut disabled, mut fixes) = (Vec::new(), Vec::new(), BTreeSet::new());
    let mut compared = 0;
    let without = ports.iter().filter(|p| p.sources.is_empty()).count();
    for port in ports.iter().filter(|p| !p.sources.is_empty()) {
        let (id, p) = (&port.ported.id, &port.ported);
        let text = match std::fs::read_to_string(&port.original) {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("{}: cannot be read, so port {id} was not compared: {e}", p.file));
                continue;
            }
        };
        compared += 1;
        let changed = port.sources.iter().filter(|s| !found(&text, s)).count();
        if changed == 0 {
            continue;
        }
        if p.enabled {
            stale.push(format!("{}:{} (port {id}): {changed} recorded source(s) no longer in the file", p.file, p.func));
            fixes.insert(format!(
                "{} records it again; update the Rust, then {}",
                fast_cmd(root, &port.project, &format!("port {id}")),
                fast_cmd(root, &port.project, &format!("verify {id}"))
            ));
        } else {
            disabled.push(format!("{id}: original changed; disabled, so not in use"));
        }
    }
    let mut counted = format!("{compared} port(s) compared with their originals");
    if !disabled.is_empty() {
        counted.push_str(&format!(", {} disabled one(s) out of date", disabled.len()));
    }
    if without > 0 {
        counted.push_str(&format!(", {without} without recorded sources"));
    }
    if problems.is_empty() && stale.is_empty() {
        return Some(Check { id: "fast-anything-sync", status: Status::Pass, summary: counted, details: disabled, fix: None });
    }
    let summary = match (problems.len(), stale.len()) {
        (_, 0) => format!("{} fast-anything file(s) could not be checked", problems.len()),
        (0, n) => format!("{n} enabled port(s) out of date with the original"),
        (p, n) => format!("{n} enabled port(s) out of date with the original, {p} file(s) could not be checked"),
    };
    let mut fix: Vec<String> = fixes.into_iter().map(|f| format!("the original changed: {f}")).collect();
    if !problems.is_empty() {
        fix.push("fix an unreadable state.json or original first".to_string());
    }
    stale.extend(problems);
    stale.extend(disabled);
    Some(Check::fail("fast-anything-sync", summary, stale, fix.join("; ")))
}

// ---------------------------------------------------------------- overlap

/// `None` unless both tools have state. The same original function in both is a failure when
/// both swaps are enabled; a function moving from one tool to the other is only a note. A
/// rust-anything manifest that cannot be used (`ra_problems`) fails: its functions are unknown.
fn overlap_check(ra: &[PortedFn], ra_problems: &[String], fa: &[PortedFn]) -> Option<Check> {
    if fa.is_empty() || (ra.is_empty() && ra_problems.is_empty()) {
        return None;
    }
    let mut both_on = Vec::new();
    let mut fixes = BTreeSet::new();
    let mut undecided: Vec<String> = ra_problems.to_vec();
    let mut notes = BTreeMap::new();
    for r in ra {
        for f in fa.iter().filter(|f| f.file == r.file && f.func == r.func) {
            let at = format!("{}:{}", r.file, r.func);
            if r.unreadable {
                // Whether rust-anything swapped it is unknown: the check cannot pass.
                undecided.push(format!("{at}: {} cannot be read, so it is unknown whether rust-anything crate {} is enabled", r.file, r.crate_dir));
                continue;
            }
            match (r.enabled, f.enabled) {
                (true, true) => {
                    both_on.push(format!("{at}: enabled in rust-anything crate {} and in fast-anything port {} ({})", r.crate_dir, f.id, f.crate_dir));
                    fixes.insert(format!("keep one: {}, or {}", f.disable, r.disable));
                }
                (false, false) => {
                    notes.insert(at.clone(), format!("{at} ported by both; neither is enabled"));
                }
                (on_ra, _) => {
                    let owner = if on_ra { r.tool } else { f.tool };
                    notes.insert(at.clone(), format!("{at} ported by both; only {owner} is enabled"));
                }
            }
        }
    }
    if !both_on.is_empty() || !undecided.is_empty() {
        both_on.sort();
        both_on.dedup();
        undecided.sort();
        undecided.dedup();
        let summary = match (both_on.len(), undecided.len()) {
            (n, 0) => format!("{n} function(s) swapped by both tools"),
            (0, u) => format!("{u} rust-anything export(s) or manifest(s) could not be checked"),
            (n, u) => format!("{n} function(s) swapped by both tools, {u} could not be checked"),
        };
        let mut fix: Vec<String> = fixes.into_iter().collect();
        if !undecided.is_empty() {
            fix.push("make each named original readable and each named rust-anything.json well formed, so the check can decide".to_string());
        }
        both_on.extend(undecided);
        return Some(Check::fail("port-overlap", summary, both_on, fix.join("; ")));
    }
    Some(Check::pass("port-overlap", if notes.is_empty() { "no function is ported by both tools".to_string() } else { notes.into_values().collect::<Vec<_>>().join("; ") }))
}

/// The checks the gate adds for repositories that use the porting tools. Each tool's state is
/// read once and shared by the checks; `exclude` is the source scope's excluded paths.
pub fn checks(root: &Path, manifests: &[PathBuf], exclude: &[String]) -> Vec<Check> {
    let (ra, ra_problems) = rust_anything_ports(root, manifests);
    let (fast, fast_problems) = read_fast(root, exclude);
    let fa: Vec<PortedFn> = fast.iter().map(|p| p.ported.clone()).collect();
    overlap_check(&ra, &ra_problems, &fa).into_iter().chain(stale_fast_ports(root, &fast, fast_problems)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(tool: &'static str, file: &str, func: &str, crate_dir: &str, enabled: bool) -> PortedFn {
        let id: String = crate_dir.rsplit('/').next().unwrap_or_default().into();
        let disable = if tool == FAST_ANYTHING { format!("fast-anything disable {id}") } else { format!("rust-anything disable {crate_dir}") };
        PortedFn { tool, file: file.into(), func: func.into(), crate_dir: crate_dir.into(), id, disable, enabled, unreadable: false }
    }

    fn overlap(ra: &[PortedFn], fa: &[PortedFn]) -> Option<Check> {
        overlap_check(ra, &[], fa)
    }

    fn sync(root: &Path) -> Option<Check> {
        let (ports, problems) = read_fast(root, &[]);
        stale_fast_ports(root, &ports, problems)
    }

    #[test]
    fn an_unreadable_original_that_overlaps_fails_and_one_that_does_not_is_ignored() {
        let mut unreadable = port(RUST_ANYTHING, "src/words.py", "slugify", "rust/textkit-rs", false);
        unreadable.unreadable = true;
        let fast = port(FAST_ANYTHING, "src/words.py", "slugify", ".fast/ports/slugify", true);
        let check = overlap(&[unreadable.clone()], &[fast]).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains("src/words.py") && d.contains("cannot be read")), "{:?}", check.details);
        let other = port(FAST_ANYTHING, "src/other.py", "g", ".fast/ports/g", true);
        assert_eq!(overlap(&[unreadable], &[other]).unwrap().status, Status::Pass);
    }

    #[test]
    fn double_swap_fails() {
        let ra = [port(RUST_ANYTHING, "src/textkit/words.py", "slugify", "rust/textkit-rs", true)];
        let fa = [port(FAST_ANYTHING, "src/textkit/words.py", "slugify", ".fast/ports/slugify", true)];
        let check = overlap(&ra, &fa).expect("both tools have ports");
        assert_eq!(check.status, Status::Fail);
        assert_eq!(check.id, "port-overlap");
        let text = check.details.join("\n");
        assert!(text.contains("rust/textkit-rs") && text.contains(".fast/ports/slugify"), "{text}");
        assert_eq!(check.fix.as_deref(), Some("keep one: fast-anything disable slugify, or rust-anything disable rust/textkit-rs"));
    }

    #[test]
    fn moving_between_tools_is_a_note() {
        let ra = [port(RUST_ANYTHING, "src/words.py", "slugify", "rust/textkit-rs", false)];
        let fa = [port(FAST_ANYTHING, "src/words.py", "slugify", ".fast/ports/slugify", true)];
        let check = overlap(&ra, &fa).expect("both tools have ports");
        assert_eq!(check.status, Status::Pass);
        assert!(check.summary.contains("src/words.py:slugify ported by both; only fast-anything is enabled"), "{}", check.summary);
        let reversed = overlap(&[port(RUST_ANYTHING, "a.py", "f", "c", true)], &[port(FAST_ANYTHING, "a.py", "f", "p", false)]).unwrap();
        assert!(reversed.summary.contains("a.py:f ported by both; only rust-anything is enabled"), "{}", reversed.summary);
    }

    #[test]
    fn no_overlap_without_both_tools() {
        let one = [port(RUST_ANYTHING, "a.py", "f", "c", true)];
        assert!(overlap(&one, &[]).is_none());
        assert!(overlap(&[], &one).is_none());
        let other = [port(FAST_ANYTHING, "b.py", "g", "p", true)];
        let check = overlap(&one, &other).expect("both tools have ports");
        assert_eq!(check.status, Status::Pass);
        assert!(check.summary.contains("no function is ported by both tools"));
    }

    #[test]
    fn state_json_is_read() {
        let state = r#"{"version": 3, "ports": {"slugify": {"id": "slugify", "file": "src/textkit/words.py", "module": "textkit.words",
            "func": "words.slugify", "ext": "x", "crate_dir": ".fast/ports/slugify", "recorded": 4, "calls_seen": 9, "verify": null,
            "enabled": true, "sources": ["def slugify(s):\n    return s"]}}}"#;
        let ports = parse_state(state).unwrap();
        assert_eq!(
            ports,
            [RawPort {
                id: "slugify".into(),
                file: "src/textkit/words.py".into(),
                func: "slugify".into(),
                crate_dir: ".fast/ports/slugify".into(),
                enabled: true,
                sources: vec!["def slugify(s):\n    return s".into()],
            }]
        );
        assert!(parse_state("{\"ports\": {\"a\": {\"file\": \"x.py\"}}}").is_err(), "a port without func and enabled is malformed");
        assert!(parse_state("[]").is_err());
        assert!(parse_state("{not json").is_err());
        assert_eq!(parse_state("{\"version\": 1}").unwrap(), []);
    }

    #[test]
    fn malformed_state_is_named() {
        assert_eq!(parse_state("[]"), Err("not a JSON object".to_string()));
        assert_eq!(parse_state("{\"ports\": {\"a\": {\"file\": \"x.py\"}}}"), Err("port `a` needs `file`, `func` and `enabled`".to_string()));
    }

    const GO_FN: &str = "func Slug(s string) string {\n\treturn strings.ToLower(s)\n}";

    #[test]
    fn an_enabled_port_block_inside_the_function_is_not_a_change() {
        let enabled = "package x\n\nfunc Slug(s string) string {\n\t// >>> fast-anything: slug >>>\n\tif r, ok := port(s); ok {\n\t\treturn r\n\t}\n\t// <<< fast-anything: slug <<<\n\treturn strings.ToLower(s)\n}\n";
        assert!(!found("package x\n\nfunc Other() {}\n", GO_FN));
        assert!(found(enabled, GO_FN), "fast-anything's block is not an edit of the original");
    }

    #[test]
    fn line_endings_and_a_bom_do_not_make_a_source_stale() {
        let crlf = "\u{feff}package x\r\n\r\nfunc Slug(s string) string {\r\n\treturn strings.ToLower(s)\r\n}\r\n";
        assert!(found(crlf, GO_FN));
        assert!(found(crlf, "\u{feff}func Slug(s string) string {\r\n\treturn strings.ToLower(s)\r\n}\r\n"));
        assert!(!found(crlf, "func Slug(s string) string {\n\treturn strings.ToUpper(s)\n}"));
    }

    #[test]
    fn const_and_let_forms_and_inline_blocks_match() {
        assert!(found("let f = (a) => a;\n", "const f = (a) => a;"));
        assert!(found("const f = (a) => a;\n", "let f = (a) => a;"));
        let kotlin = "fun f(a: Int) = /* // >>> fast-anything: f >>> */ port(a) /* // <<< fast-anything: f <<< */ a + 1\n";
        assert!(found(kotlin, "fun f(a: Int) = a + 1"));
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state(file: &str, sources: &str) -> String {
        format!(
            "{{\"ports\": {{\"slug\": {{\"id\": \"slug\", \"file\": \"{file}\", \"module\": \"m\", \"func\": \"Slug\", \"ext\": \"e\", \"crate_dir\": \".fast/ports/slug\", \"recorded\": 1, \"calls_seen\": 1, \"verify\": null, \"enabled\": true, \"sources\": {sources}}}}}}}"
        )
    }

    #[test]
    fn state_files_are_found_below_the_root_and_judged_there() {
        let root = temp("nested");
        let app = root.join("services").join("app");
        std::fs::create_dir_all(app.join(".fast")).unwrap();
        std::fs::create_dir_all(root.join("target").join(".fast")).unwrap();
        std::fs::write(root.join("target").join(".fast").join("state.json"), "{broken").unwrap();
        std::fs::write(app.join("slug.go"), "func Slug() {\n\t// >>> fast-anything: slug >>>\n\t// <<< fast-anything: slug <<<\n\treturn\n}\n").unwrap();
        std::fs::write(app.join(".fast").join("state.json"), state("slug.go", "[\"func Slug() {\\n\\treturn\\n}\"]")).unwrap();
        let ports: Vec<PortedFn> = read_fast(&root, &[]).0.into_iter().map(|p| p.ported).collect();
        assert_eq!(ports.len(), 1, "{ports:?}");
        assert_eq!(ports[0].file, "services/app/slug.go");
        assert_eq!(ports[0].crate_dir, "services/app/.fast/ports/slug");
        let check = sync(&root).expect("a fast-anything port exists");
        assert_eq!(check.status, Status::Pass, "{:?}", check.details);
        std::fs::write(app.join("slug.go"), "func Slug() {\n\treturn 1\n}\n").unwrap();
        let check = sync(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details[0].contains("services/app/slug.go:Slug (port slug)"), "{:?}", check.details);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_unreadable_original_or_state_file_fails_and_names_the_file() {
        let root = temp("unreadable");
        std::fs::create_dir_all(root.join(".fast")).unwrap();
        std::fs::write(root.join(".fast").join("state.json"), state("missing.go", "[\"func Slug() {}\"]")).unwrap();
        let check = sync(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains("missing.go")), "{:?}", check.details);
        std::fs::write(root.join(".fast").join("state.json"), "{broken").unwrap();
        let check = sync(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains(".fast/state.json")), "{:?}", check.details);
        // An older state without `sources` has nothing to compare.
        std::fs::write(root.join(".fast").join("state.json"), state("missing.go", "[]").replace(", \"sources\": []", "")).unwrap();
        assert_eq!(sync(&root).unwrap().status, Status::Pass);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(sync(&temp("none")).is_none());
    }

    #[test]
    fn rust_anything_exports_resolve_through_the_bridge_root() {
        let root = temp("bridge");
        let krate = root.join("rust").join("textkit-rs");
        std::fs::create_dir_all(&krate).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"textkit-rs\"\n").unwrap();
        std::fs::write(
            krate.join("rust-anything.json"),
            "{\"schema\": \"rust-anything/bridge@1\", \"root\": \"../..\", \"crate_name\": \"textkit\", \"exports\": [{\"name\": \"slugify\", \"file\": \"src/words.py\"}]}",
        )
        .unwrap();
        std::fs::write(root.join("src").join("words.py"), "# >>> rust-anything: textkit is on.\nx = 1\n# <<< rust-anything: textkit\n").unwrap();
        let (ports, problems) = rust_anything_ports(&root, &[krate.join("Cargo.toml")]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(ports.len(), 1);
        assert_eq!((ports[0].file.as_str(), ports[0].func.as_str(), ports[0].crate_dir.as_str(), ports[0].enabled), ("src/words.py", "slugify", "rust/textkit-rs", true));
        assert_eq!(ports[0].id, "textkit", "the manifest's crate_name, not the folder name");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_the_unit_whose_marker_is_in_the_file_is_enabled() {
        let root = temp("two-bridges");
        std::fs::create_dir_all(root.join("src")).unwrap();
        let mut manifests = Vec::new();
        for (dir, name, func) in [("a-rs", "a-rs", "slugify"), ("b-rs", "b-rs", "titleize")] {
            let krate = root.join("rust").join(dir);
            std::fs::create_dir_all(&krate).unwrap();
            std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
            std::fs::write(
                krate.join("rust-anything.json"),
                format!("{{\"schema\": \"rust-anything/bridge@1\", \"root\": \"../..\", \"crate_name\": \"{name}\", \"exports\": [{{\"name\": \"{func}\", \"file\": \"src/words.py\"}}]}}"),
            )
            .unwrap();
            manifests.push(krate.join("Cargo.toml"));
        }
        std::fs::write(
            root.join("src").join("words.py"),
            "# >>> rust-anything: a-rs is on. `rust-anything disable rust/a-rs` removes this block.\nx = 1\n# <<< rust-anything: a-rs\n",
        )
        .unwrap();
        let ra = rust_anything_ports(&root, &manifests).0;
        let enabled: Vec<(&str, bool)> = ra.iter().map(|p| (p.func.as_str(), p.enabled)).collect();
        assert_eq!(enabled, [("slugify", true), ("titleize", false)]);
        // A fast-anything port of the function whose unit is off is a move, not a double swap.
        let fast = [port(FAST_ANYTHING, "src/words.py", "titleize", ".fast/ports/titleize", true)];
        assert_eq!(overlap(&ra, &fast).unwrap().status, Status::Pass);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A bridge crate `rust/words-rs` exporting `a` and `b` from `src/words.py`.
    fn words_bridge(name: &str, manifest: &str, original: &str) -> (PathBuf, Vec<PathBuf>) {
        let root = temp(name);
        let krate = root.join("rust").join("words-rs");
        std::fs::create_dir_all(&krate).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"words-rs\"\n").unwrap();
        std::fs::write(krate.join("rust-anything.json"), manifest).unwrap();
        std::fs::write(root.join("src").join("words.py"), original).unwrap();
        (root, vec![krate.join("Cargo.toml")])
    }

    const WORDS_MANIFEST: &str = "{\"schema\": \"rust-anything/bridge@1\", \"root\": \"../..\", \"crate_name\": \"words-rs\", \"language\": \"python\", \"exports\": [{\"name\": \"a\", \"file\": \"src/words.py\"}, {\"name\": \"b\", \"file\": \"src/words.py\"}]}";

    /// `rust-anything enable --only a` on `a` and `b`: its Python block, as `python_block` writes it.
    const ONLY_A: &str = "def a(s):\n    return s\n\n\ndef b(s):\n    return s\n# >>> rust-anything: words-rs is on. `rust-anything disable ../rust/words-rs` removes this block.\ndef _rust_anything_words_rs():\n    import importlib, os, sys\n    mode = os.environ.get(\"RUST_ANYTHING_MODE\")\n    if mode == \"old\" or os.environ.get(\"RUST_ANYTHING_WORDS_RS\") == \"original\":\n        return\n    native = importlib.import_module(\"words_rs\")\n    globals().update({name: getattr(native, name) for name in [\"a\"]})\n\n\n_rust_anything_words_rs()\ndel _rust_anything_words_rs\n# <<< rust-anything: words-rs\n";

    #[test]
    fn a_partial_enable_swaps_only_the_listed_functions() {
        let (root, manifests) = words_bridge("partial", WORDS_MANIFEST, ONLY_A);
        let ra = rust_anything_ports(&root, &manifests).0;
        let enabled: Vec<(&str, bool)> = ra.iter().map(|p| (p.func.as_str(), p.enabled)).collect();
        assert_eq!(enabled, [("a", true), ("b", false)]);
        // `b` stayed with the original, so fast-anything may own it.
        let fast_b = [port(FAST_ANYTHING, "src/words.py", "b", ".fast/ports/b", true)];
        let check = overlap(&ra, &fast_b).unwrap();
        assert_eq!(check.status, Status::Pass, "{:?}", check.details);
        assert!(check.summary.contains("src/words.py:b ported by both; only fast-anything is enabled"), "{}", check.summary);
        let fast_a = [port(FAST_ANYTHING, "src/words.py", "a", ".fast/ports/a", true)];
        assert_eq!(overlap(&ra, &fast_a).unwrap().status, Status::Fail);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn every_block_format_rust_anything_writes_is_read() {
        // `js_block` (JavaScript and TypeScript), as `enable --only a` writes it.
        let js = "// >>> rust-anything: w-rs is on. `rust-anything disable ../w-rs` removes this block.\n// @ts-ignore\nconst __rustAnything_w_rs = ((p) => p)(globalThis.process)\n// @ts-ignore\nif (__rustAnything_w_rs) { a = __rustAnything_w_rs.a; ab = __rustAnything_w_rs.ab }\n// <<< rust-anything: w-rs\nfunction a() {}\nfunction b() {}\nfunction ab() {}\n";
        assert!(swaps(js, "w-rs", "a") && swaps(js, "w-rs", "ab"));
        assert!(!swaps(js, "w-rs", "b"), "not in the block's assignments");
        // `powershell_block` dot-sources the whole wrapper and names no function.
        let ps = "function A {}\n# >>> rust-anything: p-rs is on. `rust-anything disable ../p-rs` removes this block.\nif ($env:RUST_ANYTHING_MODE -ne 'old') {\n    . (Join-Path $PSScriptRoot 'w.ps1')\n}\n# <<< rust-anything: p-rs\n";
        assert!(swaps(ps, "p-rs", "A") && swaps(ps, "p-rs", "B"));
        // Another unit's block is not this unit's, and a name list belongs to its own block only.
        assert!(!swaps(js, "p-rs", "a"));
        let two =
            format!("{ONLY_A}# >>> rust-anything: other-rs is on.\n    globals().update({{name: getattr(native, name) for name in [\"b\"]}})\n# <<< rust-anything: other-rs\n");
        assert!(swaps(&two, "words-rs", "a") && !swaps(&two, "words-rs", "b") && swaps(&two, "other-rs", "b"));
    }

    #[test]
    fn fast_anything_commands_use_the_state_id_and_the_project_folder() {
        let root = temp("command");
        let port_dir = root.join("app").join(".fast").join("ports").join("words.slug");
        std::fs::create_dir_all(&port_dir).unwrap();
        let none = fast_port_command(&root, &port_dir, "verify");
        assert_eq!(none, ("fast-anything -C app verify words.slug".to_string(), Some(FOLDER_ID)), "no state: the folder name, said so");
        std::fs::write(
            root.join("app").join(".fast").join("state.json"),
            state("w.py", "[]").replace("\"crate_dir\": \".fast/ports/slug\"", "\"crate_dir\": \".fast/ports/words.slug\"").replace("\"id\": \"slug\"", "\"id\": \"words:slug\""),
        )
        .unwrap();
        assert_eq!(fast_port_command(&root, &port_dir, "verify"), ("fast-anything -C app verify words:slug".to_string(), None));
        assert_eq!(fast_port_command(&root.join("app"), &port_dir, "verify").0, "fast-anything verify words:slug");
        assert_eq!(fast_port_command(&port_dir, &port_dir, "verify").0, "fast-anything -C ../../.. verify words:slug", "the gate root is the port crate");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_disabled_stale_port_passes_and_is_named() {
        let root = temp("disabled-stale");
        std::fs::create_dir_all(root.join(".fast")).unwrap();
        std::fs::write(root.join("slug.go"), "func Slug() {\n\treturn 1\n}\n").unwrap();
        std::fs::write(root.join(".fast").join("state.json"), state("slug.go", "[\"func Slug() {\\n\\treturn\\n}\"]").replace("\"enabled\": true", "\"enabled\": false")).unwrap();
        let check = sync(&root).unwrap();
        assert_eq!(check.status, Status::Pass, "fast-anything does not run a disabled port: {:?}", check.details);
        assert_eq!(check.details, ["slug: original changed; disabled, so not in use"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ports_without_recorded_sources_are_not_counted_as_matching() {
        let root = temp("no-sources");
        std::fs::create_dir_all(root.join(".fast")).unwrap();
        std::fs::write(root.join("slug.go"), "func Slug() {\n\treturn\n}\n").unwrap();
        std::fs::write(root.join(".fast").join("state.json"), state("slug.go", "[\"func Slug() {\\n\\treturn\\n}\"]")).unwrap();
        assert_eq!(sync(&root).unwrap().summary, "1 port(s) compared with their originals");
        std::fs::write(root.join(".fast").join("state.json"), state("slug.go", "[]").replace(", \"sources\": []", "")).unwrap();
        assert_eq!(sync(&root).unwrap().summary, "0 port(s) compared with their originals, 1 without recorded sources");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_bridge_manifest_without_crate_name_fails_naming_it() {
        let manifest = WORDS_MANIFEST.replace(", \"crate_name\": \"words-rs\"", "");
        let (root, manifests) = words_bridge("no-crate-name", &manifest, ONLY_A);
        std::fs::create_dir_all(root.join(".fast")).unwrap();
        std::fs::write(root.join(".fast").join("state.json"), state("src/words.py", "[]")).unwrap();
        let found = checks(&root, &manifests, &[]);
        assert!(found.iter().any(|c| c.id == "fast-anything-sync"), "the other tool's check still runs");
        let overlap = found.iter().find(|c| c.id == "port-overlap").expect("both tools have state");
        assert_eq!(overlap.status, Status::Fail);
        assert!(overlap.details.iter().any(|d| d.contains("rust/words-rs/rust-anything.json") && d.contains("crate_name")), "{:?}", overlap.details);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
