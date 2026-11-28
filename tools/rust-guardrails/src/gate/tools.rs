//! State of the two porting tools that can share a repository with this skill:
//! rust-anything (`rust-anything.json` in a bridge crate) and fast-anything
//! (`.fast/state.json`). Both only read here, never written. A function has one owner: two
//! enabled swaps of the same original function stack up, and a fast-anything port whose
//! recorded source is gone from the original may be stale.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Check;
use crate::analyzers::relativize;
use crate::json::{self, Value};
use crate::scan;

const RUST_ANYTHING: &str = "rust-anything";
const FAST_ANYTHING: &str = "fast-anything";
/// Directories `.fast` is not looked for in: build outputs, VCS data and dependency caches.
const NOT_WALKED: &[&str] = &[".git", "target", "node_modules", ".venv", "venv"];

/// A function one of the porting tools moved to Rust.
#[derive(Debug, Clone)]
pub struct PortedFn {
    pub tool: &'static str,
    /// The original file, relative to the gate root with `/` separators.
    pub file: String,
    pub func: String,
    /// The Rust crate holding the port, in the same form.
    pub crate_dir: String,
    /// What the tool's disable command takes: the fast-anything port id, or the rust-anything
    /// crate name.
    pub id: String,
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
    id: String,
    original: PathBuf,
    sources: Vec<String>,
}

fn rel_to_root(root: &Path, path: &Path) -> String {
    relativize(root, &path.to_string_lossy()).unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"))
}

// ---------------------------------------------------------------- rust-anything

/// The functions each bridge crate among `manifests` (selected `Cargo.toml` paths) exports,
/// from its `rust-anything.json`. rust-anything writes one marker per unit into the original,
/// `>>> rust-anything: <crate_name> is on.`; an export is enabled when its own bridge's marker
/// is there, not when another unit's is.
pub fn rust_anything_ports(root: &Path, manifests: &[PathBuf]) -> Vec<PortedFn> {
    let dirs: BTreeSet<&Path> = manifests.iter().filter_map(|m| m.parent()).collect();
    let mut out = Vec::new();
    for dir in dirs.into_iter().filter(|d| scan::is_rust_anything_bridge(d)) {
        let Some(manifest) = std::fs::read_to_string(dir.join("rust-anything.json")).ok().and_then(|t| json::parse(&t).ok()) else { continue };
        let repo = crate::project_rules::repo_of(dir);
        let crate_dir = rel_to_root(root, dir);
        let crate_name = Some(manifest.str_of("crate_name")).filter(|n| !n.is_empty()).or_else(|| dir.file_name().and_then(|n| n.to_str())).unwrap_or_default();
        let marker = format!(">>> rust-anything: {crate_name} is on.");
        for export in manifest.get("exports").map_or(&[][..], Value::as_array) {
            let (file, name) = (export.str_of("file"), export.str_of("name"));
            if file.is_empty() || name.is_empty() {
                continue;
            }
            let original = repo.join(file.replace('\\', "/"));
            let text = std::fs::read_to_string(&original);
            let enabled = text.as_ref().is_ok_and(|t| t.lines().any(|l| l.contains(&marker)));
            out.push(PortedFn {
                tool: RUST_ANYTHING,
                file: rel_to_root(root, &original),
                func: name.to_string(),
                crate_dir: crate_dir.clone(),
                id: crate_name.to_string(),
                enabled,
                unreadable: text.is_err(),
            });
        }
    }
    out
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

/// Every directory named `.fast` under `root`. `.fast/` is partly Git-ignored, so the Git
/// inventory cannot be used to find `state.json`.
fn fast_dirs(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            // `file_type` does not follow symbolic links: a link cannot lead the walk out of the root.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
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

/// The ports of every `.fast/state.json` under `root`, and a message naming each state file
/// that could not be read or understood.
fn read_fast(root: &Path) -> (Vec<FastPort>, Vec<String>) {
    let (mut ports, mut problems) = (Vec::new(), Vec::new());
    for fast in fast_dirs(root) {
        let state = fast.join("state.json");
        let Some(project) = fast.parent() else { continue };
        let shown = rel_to_root(root, &state);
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
                            id: p.id.clone(),
                            enabled: p.enabled,
                            unreadable: false,
                        },
                        id: p.id,
                        original,
                        sources: p.sources,
                    });
                }
            }
        }
    }
    (ports, problems)
}

/// The functions fast-anything ported in every project under `root`.
pub fn fast_anything_ports(root: &Path) -> Vec<PortedFn> {
    read_fast(root).0.into_iter().map(|p| p.ported).collect()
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

/// `None` without fast-anything ports. A port is stale when one of its recorded sources is no
/// longer in its original. Unlike fast-anything, which then calls the port current, an
/// original that cannot be read fails: nothing was compared.
pub fn stale_fast_ports(root: &Path) -> Option<Check> {
    let (ports, mut problems) = read_fast(root);
    if ports.is_empty() && problems.is_empty() {
        return None;
    }
    let mut stale = Vec::new();
    for port in ports.iter().filter(|p| !p.sources.is_empty()) {
        match std::fs::read_to_string(&port.original) {
            Err(e) => problems.push(format!("{}: cannot be read, so port {} was not compared: {e}", port.ported.file, port.id)),
            Ok(text) => {
                let changed = port.sources.iter().filter(|s| !found(&text, s)).count();
                if changed > 0 {
                    stale.push(format!("{}:{} (port {}): {changed} recorded source(s) no longer in the file", port.ported.file, port.ported.func, port.id));
                }
            }
        }
    }
    if problems.is_empty() && stale.is_empty() {
        return Some(Check::pass("fast-anything-sync", format!("{} port(s) match their originals", ports.len())));
    }
    let summary = match (problems.len(), stale.len()) {
        (_, 0) => format!("{} fast-anything file(s) could not be checked", problems.len()),
        (0, n) => format!("{n} port(s) out of date with the original"),
        (p, n) => format!("{n} port(s) out of date with the original, {p} file(s) could not be checked"),
    };
    stale.extend(problems);
    Some(Check::fail(
        "fast-anything-sync",
        summary,
        stale,
        "the original changed: fast-anything port <id> re-records it, then fast-anything verify <id>; fix an unreadable state.json or original first",
    ))
}

// ---------------------------------------------------------------- overlap

/// `None` unless both tools have ports. The same original function in both is a failure when
/// both swaps are enabled; a function moving from one tool to the other is only a note.
pub fn overlap_check(ra: &[PortedFn], fa: &[PortedFn]) -> Option<Check> {
    if ra.is_empty() || fa.is_empty() {
        return None;
    }
    let mut both_on = Vec::new();
    let mut fixes = BTreeSet::new();
    let mut undecided = Vec::new();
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
                    fixes.insert(format!("keep one: fast-anything disable {}, or rust-anything disable {}", f.id, r.crate_dir));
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
            (0, u) => format!("{u} function(s) ported by both tools could not be checked"),
            (n, u) => format!("{n} function(s) swapped by both tools, {u} could not be checked"),
        };
        let mut fix: Vec<String> = fixes.into_iter().collect();
        if !undecided.is_empty() {
            fix.push("make the original readable so the check can decide".to_string());
        }
        both_on.extend(undecided);
        return Some(Check::fail("port-overlap", summary, both_on, fix.join("; ")));
    }
    Some(Check::pass("port-overlap", if notes.is_empty() { "no function is ported by both tools".to_string() } else { notes.into_values().collect::<Vec<_>>().join("; ") }))
}

/// The checks the gate adds for repositories that use the porting tools.
pub fn checks(root: &Path, manifests: &[PathBuf]) -> Vec<Check> {
    let ra = rust_anything_ports(root, manifests);
    let fa = fast_anything_ports(root);
    overlap_check(&ra, &fa).into_iter().chain(stale_fast_ports(root)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::Status;

    fn port(tool: &'static str, file: &str, func: &str, crate_dir: &str, enabled: bool) -> PortedFn {
        PortedFn {
            tool,
            file: file.into(),
            func: func.into(),
            crate_dir: crate_dir.into(),
            id: crate_dir.rsplit('/').next().unwrap_or_default().into(),
            enabled,
            unreadable: false,
        }
    }

    #[test]
    fn an_unreadable_original_that_overlaps_fails_and_one_that_does_not_is_ignored() {
        let mut unreadable = port(RUST_ANYTHING, "src/words.py", "slugify", "rust/textkit-rs", false);
        unreadable.unreadable = true;
        let fast = port(FAST_ANYTHING, "src/words.py", "slugify", ".fast/ports/slugify", true);
        let check = overlap_check(&[unreadable.clone()], &[fast]).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains("src/words.py") && d.contains("cannot be read")), "{:?}", check.details);
        let other = port(FAST_ANYTHING, "src/other.py", "g", ".fast/ports/g", true);
        assert_eq!(overlap_check(&[unreadable], &[other]).unwrap().status, Status::Pass);
    }

    #[test]
    fn double_swap_fails() {
        let ra = [port(RUST_ANYTHING, "src/textkit/words.py", "slugify", "rust/textkit-rs", true)];
        let fa = [port(FAST_ANYTHING, "src/textkit/words.py", "slugify", ".fast/ports/slugify", true)];
        let check = overlap_check(&ra, &fa).expect("both tools have ports");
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
        let check = overlap_check(&ra, &fa).expect("both tools have ports");
        assert_eq!(check.status, Status::Pass);
        assert!(check.summary.contains("src/words.py:slugify ported by both; only fast-anything is enabled"), "{}", check.summary);
        let reversed = overlap_check(&[port(RUST_ANYTHING, "a.py", "f", "c", true)], &[port(FAST_ANYTHING, "a.py", "f", "p", false)]).unwrap();
        assert!(reversed.summary.contains("a.py:f ported by both; only rust-anything is enabled"), "{}", reversed.summary);
    }

    #[test]
    fn no_overlap_without_both_tools() {
        let one = [port(RUST_ANYTHING, "a.py", "f", "c", true)];
        assert!(overlap_check(&one, &[]).is_none());
        assert!(overlap_check(&[], &one).is_none());
        let other = [port(FAST_ANYTHING, "b.py", "g", "p", true)];
        let check = overlap_check(&one, &other).expect("both tools have ports");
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
        let ports = fast_anything_ports(&root);
        assert_eq!(ports.len(), 1, "{ports:?}");
        assert_eq!(ports[0].file, "services/app/slug.go");
        assert_eq!(ports[0].crate_dir, "services/app/.fast/ports/slug");
        let check = stale_fast_ports(&root).expect("a fast-anything port exists");
        assert_eq!(check.status, Status::Pass, "{:?}", check.details);
        std::fs::write(app.join("slug.go"), "func Slug() {\n\treturn 1\n}\n").unwrap();
        let check = stale_fast_ports(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details[0].contains("services/app/slug.go:Slug (port slug)"), "{:?}", check.details);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_unreadable_original_or_state_file_fails_and_names_the_file() {
        let root = temp("unreadable");
        std::fs::create_dir_all(root.join(".fast")).unwrap();
        std::fs::write(root.join(".fast").join("state.json"), state("missing.go", "[\"func Slug() {}\"]")).unwrap();
        let check = stale_fast_ports(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains("missing.go")), "{:?}", check.details);
        std::fs::write(root.join(".fast").join("state.json"), "{broken").unwrap();
        let check = stale_fast_ports(&root).unwrap();
        assert_eq!(check.status, Status::Fail);
        assert!(check.details.iter().any(|d| d.contains(".fast/state.json")), "{:?}", check.details);
        // An older state without `sources` has nothing to compare.
        std::fs::write(root.join(".fast").join("state.json"), state("missing.go", "[]").replace(", \"sources\": []", "")).unwrap();
        assert_eq!(stale_fast_ports(&root).unwrap().status, Status::Pass);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(stale_fast_ports(&temp("none")).is_none());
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
            "{\"schema\": \"rust-anything/bridge@1\", \"root\": \"../..\", \"exports\": [{\"name\": \"slugify\", \"file\": \"src/words.py\"}]}",
        )
        .unwrap();
        std::fs::write(root.join("src").join("words.py"), "# >>> rust-anything: textkit-rs is on.\nx = 1\n# <<< rust-anything: textkit-rs\n").unwrap();
        let ports = rust_anything_ports(&root, &[krate.join("Cargo.toml")]);
        assert_eq!(ports.len(), 1);
        assert_eq!((ports[0].file.as_str(), ports[0].func.as_str(), ports[0].crate_dir.as_str(), ports[0].enabled), ("src/words.py", "slugify", "rust/textkit-rs", true));
        assert_eq!(ports[0].id, "textkit-rs", "no crate_name key: the folder name stands in");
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
        let ra = rust_anything_ports(&root, &manifests);
        let enabled: Vec<(&str, bool)> = ra.iter().map(|p| (p.func.as_str(), p.enabled)).collect();
        assert_eq!(enabled, [("slugify", true), ("titleize", false)]);
        // A fast-anything port of the function whose unit is off is a move, not a double swap.
        let fast = [port(FAST_ANYTHING, "src/words.py", "titleize", ".fast/ports/titleize", true)];
        assert_eq!(overlap_check(&ra, &fast).unwrap().status, Status::Pass);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
