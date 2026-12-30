//! Source scanning: file discovery, engine selection (syn AST or text heuristic),
//! crate-wide type metrics and profile-based severity adjustment.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::glob;
use crate::model::{Category, Confidence, Finding, Profile, Severity};
use crate::rules;

#[cfg(feature = "ast")]
pub mod ast;
pub mod heuristic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineChoice {
    Auto,
    Ast,
    Heuristic,
}

impl EngineChoice {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(EngineChoice::Auto),
            "ast" => Some(EngineChoice::Ast),
            "heuristic" => Some(EngineChoice::Heuristic),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScanConfig {
    pub root: PathBuf,
    pub profile: Profile,
    pub hot: Vec<String>,
    pub exclude: Vec<String>,
    pub max_file_lines: usize,
    #[cfg_attr(not(feature = "ast"), allow(dead_code))]
    pub max_fn_lines: usize,
    pub max_fields: usize,
    pub max_methods: usize,
    pub engine: EngineChoice,
    /// Also scan `tests/`, `benches/` and `#[cfg(test)]` module files.
    pub include_tests: bool,
    pub include_ignored: bool,
    /// When set, scan only `.rs` files changed against this Git revision (plus untracked).
    pub changed_base: Option<String>,
}

/// Per-type size facts collected by the AST engine and merged crate-wide.
#[derive(Debug, Clone, Default)]
pub struct TypeStat {
    pub file: String,
    pub line: usize,
    pub fields: usize,
    pub inherent_methods: usize,
    pub impl_blocks: usize,
}

/// Trait declaration collected by the AST engine for crate-wide single-impl analysis.
#[derive(Debug, Clone)]
pub struct TraitDecl {
    pub name: String,
    pub file: String,
    pub line: usize,
    pub internal: bool,
    pub has_methods: bool,
    pub has_supertraits: bool,
}

/// Concrete trait implementation collected by the AST engine.
#[derive(Debug, Clone)]
pub struct TraitImplRef {
    pub trait_name: String,
    pub target_name: String,
    pub blanket: bool,
}

/// Candidate inherent delegating impl block collected for crate-wide verification.
#[derive(Debug, Clone)]
pub struct DelegatingImpl {
    pub type_name: String,
    pub field_name: String,
    pub method_count: usize,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Default)]
pub struct FileScan {
    pub findings: Vec<Finding>,
    pub types: Vec<(String, TypeStat)>,
    pub traits: Vec<TraitDecl>,
    pub trait_impls: Vec<TraitImplRef>,
    /// Single-field tuple structs and `#[repr(transparent)]` newtypes (never delegating wrappers).
    pub protected_wrappers: Vec<String>,
    /// Structs that implement any trait (Drop, Deref, AsRef, ports, etc.).
    pub trait_impl_targets: Vec<String>,
    /// Candidate inherent impls whose receiver methods all forward 1:1 to one field.
    pub delegating_impls: Vec<DelegatingImpl>,
    /// The file carries `#![cfg(test)]`.
    pub test_only: bool,
    /// Out-of-line module source candidates, resolved relative to the scan root.
    pub modules: Vec<ModuleRef>,
    /// Signals for `gate` only (AST engine). Kept out of `findings` so report rule IDs,
    /// debt baselines and output schemas do not change.
    pub gate_hits: Vec<GateHit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateHit {
    /// Gate check id: `unfinished`, `panic-in-result-fn`, `unsafe-docs`, `literal`,
    /// `recording-read`, `error-path` or `error-path-combinator` (`ok_or`, `ok_or_else`, `map_err`).
    pub check: &'static str,
    pub file: String,
    pub line: usize,
    pub detail: String,
    /// Identity without the line, for `literal` (`s<text>` or `n<f64 bits>`) and
    /// both error paths (`variant:<Name>` or `message:<static prefix>`); empty otherwise.
    pub key: String,
}

/// What the test code of one file says, for the gate checks that compare production code
/// with its tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestTerms {
    /// Identifiers anywhere in test code (variant names, paths, functions).
    pub idents: BTreeSet<String>,
    /// String literals anywhere in test code.
    pub strings: BTreeSet<String>,
    /// String literals inside `assert*!` macros: expected values.
    pub assert_strings: BTreeSet<String>,
    /// Numeric literals inside `assert*!` macros, as `f64` bits.
    pub assert_numbers: BTreeSet<u64>,
}

/// Test inventory of one file, compared by `gate` against its last passing run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TestCounts {
    /// Functions with a `#[test]`-like attribute (`#[test]`, `#[tokio::test]`, ...).
    pub tests: usize,
    /// `assert*!`, `debug_assert*!` and `prop_assert*!` invocations in test code.
    pub asserts: usize,
    /// Test functions marked `#[ignore]`.
    pub ignored: usize,
    /// Asserts that pin a value: `assert_eq!`/`assert_ne!` (also `debug_`/`prop_`) and
    /// `assert!(matches!(x, P))` with a specific pattern.
    pub strong: usize,
    /// Asserts that prove little: `assert!(true)`, `assert!(x.is_ok())` (or `is_err`,
    /// `is_some`, `is_none`) and `assert!(matches!(x, Ok(_)))` (or `Err(_)`, `Some(_)`, `None`, `_`).
    pub weak: usize,
}

#[derive(Debug)]
pub struct ModuleRef {
    pub candidates: Vec<String>,
    pub test_only: bool,
    /// A path-directed source has a different default child directory in Rust.
    pub path_attr: bool,
    pub in_path_file: bool,
}

#[derive(Debug)]
pub struct ScanResult {
    pub files_scanned: usize,
    pub lines_scanned: usize,
    /// "ast", "heuristic" or "ast+heuristic-fallback".
    pub engine: &'static str,
    pub findings: Vec<Finding>,
    /// Test files left out (`tests/`, `benches/`, `#![cfg(test)]`, `#[cfg(test)] mod x;`).
    pub test_files_skipped: usize,
    /// Directories not descended into (VCS, cargo target dirs, tool caches).
    pub dirs_skipped: Vec<String>,
    pub scope_note: String,
    /// Cargo analysis consumes the same selected inventory as the source scan.
    pub cargo_manifests: Vec<PathBuf>,
    /// Gate signals from the selected production files.
    pub gate_hits: Vec<GateHit>,
    /// Generated binding files left out of the scan (rust-anything and fast-anything).
    pub generated_skipped: usize,
    /// The tools that own the skipped files, for messages: see `tool_names`.
    pub generated_tools: String,
}

pub fn ast_available() -> bool {
    cfg!(feature = "ast")
}

struct Scanned {
    rel: String,
    hot: bool,
    lines: usize,
    scan: FileScan,
    extra: Vec<Finding>,
}

/// Binding files that rust-anything (github.com/erkamyaman/rust-anything) generates in a
/// bridge crate from the signatures in `src/port.rs`. Agents write only `port.rs`, and
/// `rust-anything gate` checks these files; this list mirrors that tool's own.
const RUST_ANYTHING_GENERATED: [&str; 8] = ["lib.rs", "js.rs", "pinned.rs", "pyconv.rs", "pynum.rs", "rbconv.rs", "utf16.rs", "wire.rs"];

/// A rust-anything bridge crate: `rust-anything.json` with a `rust-anything/bridge@N` schema
/// beside `Cargo.toml`. Other rust-anything schemas (app front door, reports) generate no
/// bindings here.
pub fn is_rust_anything_bridge(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file()
        && fs::read_to_string(dir.join("rust-anything.json"))
            .ok()
            .and_then(|s| crate::json::parse(&s).ok())
            .is_some_and(|v| v.str_of("schema").starts_with("rust-anything/bridge@"))
}

/// The tool that owns a generated binding file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeneratedBy {
    RustAnything,
    FastAnything,
}

/// A fast-anything port crate: `<project>/.fast/ports/<id>/` with a `Cargo.toml`.
pub fn is_fast_anything_port(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file()
        && dir.parent().is_some_and(|ports| ports.file_name().is_some_and(|n| n == "ports") && ports.parent().and_then(Path::file_name).is_some_and(|n| n == ".fast"))
}

/// Crates that build a Python or Node extension module: `pyo3` with `extension-module` on
/// its dependency line or table, or `napi`. Line-based reading of `Cargo.toml` (no TOML
/// parser): a `pyo3` table's features are looked for in the lines up to the next table
/// header; features set through `[workspace.dependencies]` inheritance or on a `pyo3` line
/// split over several lines are not seen. A `[features]` entry that enables
/// `pyo3/extension-module` (the maturin layout) counts when `pyo3` is a dependency. Misses lean to "not an extension crate".
pub fn extension_crate(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else { return false };
    let (mut pyo3_table, mut features_table) = (false, false);
    let (mut pyo3, mut extension_module) = (false, false);
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if line.starts_with('[') {
            let name = table_name(line);
            pyo3_table = name.ends_with("dependencies.pyo3");
            features_table = name == "features";
            if pyo3_table {
                pyo3 = true;
            }
            if name.ends_with("dependencies.napi") {
                return true;
            }
            continue;
        }
        let key = line.split(['=', '.']).next().map_or("", str::trim);
        if key == "napi" {
            return true;
        }
        if key == "pyo3" {
            pyo3 = true;
            extension_module |= line.contains("extension-module");
        } else if pyo3_table {
            extension_module |= line.contains("extension-module");
        } else if features_table {
            // maturin's pattern: `extension-module = ["pyo3/extension-module"]`, possibly over several lines.
            extension_module |= line.contains("pyo3/extension-module");
        }
    }
    pyo3 && extension_module
}

/// The table a `[...]` header line opens, without brackets or a trailing `# comment`.
fn table_name(header: &str) -> &str {
    header.split('#').next().unwrap_or("").trim().trim_start_matches('[').trim_end_matches(']').trim()
}

/// The manifest in `dir` is a workspace root with members: a `[workspace]` table with a non-empty
/// `members` array, or a `[workspace]` table and a `path` dependency, which Cargo makes a member
/// implicitly. An empty `[workspace]` (fast-anything writes one so its port is a crate of its own)
/// has none. Line-based like `extension_crate`; `exclude` is not read and path dependencies outside
/// the directory still count, so misses lean to "has members".
pub fn declares_workspace_members(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else { return false };
    let (mut table, mut workspace, mut members, mut path_dependency) = ("", false, false, false);
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if line.starts_with('[') {
            table = table_name(line);
            workspace |= table == "workspace";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value): (&str, String) = (key.trim(), value.chars().filter(|c| !c.is_whitespace()).collect());
        if table == "workspace" && key == "members" {
            members = !value.starts_with("[]");
        } else if table.ends_with("dependencies") {
            path_dependency |= value.contains("{path=") || value.contains(",path=");
        } else if table.contains("dependencies.") {
            path_dependency |= key == "path";
        }
    }
    workspace && (members || path_dependency)
}

/// Generated binding files among the selected manifests, with the tool that owns them:
/// the rust-anything bridge crates' list, and the `src/lib.rs` glue of a fast-anything port
/// that has a `src/port.rs` (Python and Node/TS ports have none: their `lib.rs` is the port).
pub fn generated_bindings(manifests: &[PathBuf]) -> BTreeMap<PathBuf, GeneratedBy> {
    let mut out = BTreeMap::new();
    for dir in manifests.iter().filter_map(|m| m.parent()) {
        if is_rust_anything_bridge(dir) {
            out.extend(RUST_ANYTHING_GENERATED.iter().map(|name| (dir.join("src").join(name), GeneratedBy::RustAnything)));
        } else if is_fast_anything_port(dir) && dir.join("src").join("port.rs").is_file() {
            out.insert(dir.join("src").join("lib.rs"), GeneratedBy::FastAnything);
        }
    }
    out
}

/// `rust-anything gate`, `fast-anything verify`, or both, for the tools that own skipped files.
pub fn tool_names<'a>(owners: impl IntoIterator<Item = &'a GeneratedBy>) -> String {
    let owners: BTreeSet<_> = owners.into_iter().collect();
    let names: Vec<_> = owners
        .iter()
        .map(|o| match o {
            GeneratedBy::RustAnything => "rust-anything gate",
            GeneratedBy::FastAnything => "fast-anything verify",
        })
        .collect();
    names.join(" and ")
}

/// `tests/` and `benches/` directories hold integration tests and benchmarks.
pub fn is_test_path(rel: &str) -> bool {
    rel.split('/').rev().skip(1).any(|seg| seg == "tests" || seg == "benches")
}

/// Only remove a test-reachable file when no production root also reaches it.
/// Unreferenced sources stay in scope: this is module selection, not dead-code analysis.
fn test_module_files(files: &[Scanned], target_roots: &BTreeSet<String>) -> BTreeSet<String> {
    let by_path: BTreeMap<_, _> = files.iter().enumerate().map(|(i, s)| (s.rel.as_str(), i)).collect();
    // A source can be loaded both normally and with #[path]. Track both module
    // directory contexts rather than guessing the child directory from its stem.
    let mut edges = vec![Vec::new(); files.len() * 2];
    let mut incoming = BTreeSet::new();
    for (i, s) in files.iter().enumerate() {
        for m in &s.scan.modules {
            for candidate in &m.candidates {
                if let Some(&j) = by_path.get(candidate.as_str()) {
                    let target = j * 2 + usize::from(m.path_attr);
                    edges[i * 2 + usize::from(m.in_path_file)].push((target, m.test_only));
                    incoming.insert(j);
                }
            }
        }
    }
    let mut tests = BTreeSet::new();
    let mut production = BTreeSet::new();
    let mut pending: Vec<_> = files
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let target = target_roots.contains(&s.rel);
            (!incoming.contains(&i) || target || s.scan.test_only).then_some((i * 2 + usize::from(target), s.scan.test_only))
        })
        .collect();
    while let Some((i, test_context)) = pending.pop() {
        let reached = if test_context { &mut tests } else { &mut production };
        if !reached.insert(i) {
            continue;
        }
        for &(j, test) in &edges[i] {
            pending.push((j, test_context || test || files[j / 2].scan.test_only));
        }
    }
    let test_files: BTreeSet<_> = tests.iter().map(|i| i / 2).collect();
    let production_files: BTreeSet<_> = production.iter().map(|i| i / 2).collect();
    test_files.difference(&production_files).map(|&i| files[i].rel.clone()).collect()
}

/// Narrow target hints, not a Cargo TOML parser. Recognized paths establish extra
/// production roots; ambiguous target syntax retains package sources conservatively.
fn production_roots(root: &Path, manifests: &[PathBuf], files: &[Scanned]) -> (BTreeSet<String>, bool) {
    fn plain_string(value: &str) -> Option<&str> {
        let quote = value.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let rest = &value[1..];
        let end = rest.find(quote)?;
        let tail = rest[end + 1..].trim();
        if (!tail.is_empty() && !tail.starts_with('#')) || (quote == '"' && rest[..end].contains('\\')) {
            return None;
        }
        Some(&rest[..end])
    }
    let mut roots = BTreeSet::new();
    let mut package_dirs = Vec::new();
    let mut uncertain = false;
    for manifest in manifests {
        let dir = manifest.parent().unwrap_or(root);
        package_dirs.push(dir);
        let mut hints = Vec::new();
        let (mut autolib, mut autobins, mut autoexamples, mut build_script, mut lib_table, mut lib_path) = (true, true, true, true, false, false);
        let mut ambiguous = false;
        let mut section = "";
        let source = fs::read_to_string(manifest).unwrap_or_else(|_| {
            ambiguous = true;
            String::new()
        });
        // Multiline values can contain apparent table headers. Do not guess.
        ambiguous |= source.contains("\"\"\"") || source.contains("'''");
        for raw in source.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                let header = line.split('#').next().unwrap_or("").trim();
                section = match header {
                    "[package]" => "package",
                    "[lib]" => {
                        lib_table = true;
                        "lib"
                    }
                    "[[bin]]" => {
                        hints.push(None);
                        "bin"
                    }
                    "[[example]]" => {
                        hints.push(None);
                        "example"
                    }
                    _ => {
                        let table = header.trim_matches(['[', ']', ' ', '\'', '"']);
                        if matches!(table, "lib" | "bin" | "example" | "package") || ["lib.", "bin.", "example.", "package."].iter().any(|prefix| table.starts_with(prefix)) {
                            ambiguous = true;
                        }
                        "other"
                    }
                };
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim().trim_matches(['\'', '"']), value.trim());
            if section.is_empty() && (matches!(key, "lib" | "bin" | "example" | "package") || ["lib.", "bin.", "example.", "package."].iter().any(|prefix| key.starts_with(prefix)))
            {
                ambiguous = true;
            }
            if section == "package" && matches!(key, "autolib" | "autobins" | "autoexamples") {
                let parsed = match value.split('#').next().unwrap_or("").trim() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                };
                match (key, parsed) {
                    ("autolib", Some(v)) => autolib = v,
                    ("autobins", Some(v)) => autobins = v,
                    ("autoexamples", Some(v)) => autoexamples = v,
                    _ => ambiguous = true,
                }
            }
            if section == "package" && key == "build" {
                match value.split('#').next().unwrap_or("").trim() {
                    "false" => build_script = false,
                    "true" => build_script = true,
                    _ => {
                        build_script = false;
                        if let Some(path) = plain_string(value).filter(|p| !Path::new(p).is_absolute()) {
                            hints.push(Some(dir.join(path)));
                        } else {
                            ambiguous = true;
                        }
                    }
                }
            }
            if matches!(section, "lib" | "bin" | "example") && key == "path" {
                if let Some(path) = plain_string(value) {
                    if Path::new(path).is_absolute() {
                        ambiguous = true;
                    } else {
                        let path = dir.join(path);
                        if section == "lib" {
                            lib_path = true;
                            hints.push(Some(path));
                        } else if let Some(hint) = hints.last_mut() {
                            *hint = Some(path);
                        }
                    }
                } else {
                    ambiguous = true;
                }
            }
        }
        // A named target declaration without a plain path needs Cargo's inference.
        ambiguous |= hints.iter().any(Option::is_none);
        let explicit: BTreeSet<_> = hints.into_iter().flatten().filter_map(|p| p.canonicalize().ok()).collect();
        for file in files {
            let path = root.join(&file.rel);
            if path.canonicalize().ok().is_some_and(|p| explicit.contains(&p)) {
                roots.insert(file.rel.clone());
                continue;
            }
            let Ok(local) = path.strip_prefix(dir) else {
                continue;
            };
            let local = local.to_string_lossy().replace('\\', "/");
            let default_lib = local == "src/lib.rs" && !lib_path && (autolib || lib_table);
            let default_bin = autobins
                && (local == "src/main.rs"
                    || local.strip_prefix("src/bin/").is_some_and(|p| {
                        let parts: Vec<_> = p.split('/').collect();
                        (parts.len() == 1 && p.ends_with(".rs")) || (parts.len() == 2 && parts[1] == "main.rs")
                    }));
            let default_example = autoexamples
                && local.strip_prefix("examples/").is_some_and(|p| {
                    let parts: Vec<_> = p.split('/').collect();
                    (parts.len() == 1 && p.ends_with(".rs")) || (parts.len() == 2 && parts[1] == "main.rs")
                });
            if ambiguous || default_lib || default_bin || default_example || (build_script && local == "build.rs") {
                roots.insert(file.rel.clone());
            }
        }
        uncertain |= ambiguous;
    }
    for file in files {
        let path = root.join(&file.rel);
        if !package_dirs.iter().any(|dir| path.starts_with(dir)) && matches!(file.rel.as_str(), "lib.rs" | "main.rs") {
            roots.insert(file.rel.clone());
        }
    }
    (roots, uncertain)
}

pub fn run(c: &ScanConfig) -> Result<ScanResult, String> {
    let use_ast = match c.engine {
        EngineChoice::Heuristic => false,
        EngineChoice::Auto => ast_available(),
        EngineChoice::Ast if ast_available() => true,
        EngineChoice::Ast => return Err("this build has no AST engine; rebuild with `--features ast` or use `--engine heuristic`".into()),
    };
    let mut inventory = crate::scope::discover(&c.root, &c.exclude, c.include_ignored)?;
    let changed = match &c.changed_base {
        Some(base) => Some((base.as_str(), crate::scope::changed_files(&c.root, base)?)),
        None => None,
    };
    let mut changed_rs = 0usize;
    let cargo_manifests: Vec<PathBuf> = inventory.files.iter().filter(|p| p.file_name().is_some_and(|n| n == "Cargo.toml")).cloned().collect();
    let mut findings = Vec::new();
    let mut scanned_files = Vec::new();
    let mut test_files_skipped = 0usize;
    let mut fallbacks = 0usize;
    let generated = generated_bindings(&cargo_manifests);
    let mut generated_skipped = 0usize;
    let mut skipped_by = BTreeSet::new();
    for path in inventory.files.into_iter().filter(|p| p.extension().is_some_and(|x| x == "rs")) {
        let rel = path.strip_prefix(&c.root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        if glob::any(&c.exclude, &rel) {
            continue;
        }
        if let Some((_, set)) = &changed {
            if !set.contains(&crate::scope::key_of(&rel)) {
                continue;
            }
            changed_rs += 1;
        }
        if let Some(owner) = generated.get(&path) {
            generated_skipped += 1;
            skipped_by.insert(*owner);
            continue;
        }
        if !c.include_tests && is_test_path(&rel) {
            test_files_skipped += 1;
            continue;
        }
        let content = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                findings.push(rules::finding("read_error", Confidence::Heuristic).at(&rel, 0).evidence(e.to_string()));
                continue;
            }
        };
        let mut extra = Vec::new();
        let scan = if use_ast {
            match ast_scan(c, &rel, &content) {
                Ok(s) => s,
                Err(parse_err) => {
                    fallbacks += 1;
                    extra.push(rules::finding("parse_fallback", Confidence::Heuristic).at(&rel, 0).evidence(parse_err));
                    heuristic::scan(&rel, &content)
                }
            }
        } else {
            heuristic::scan(&rel, &content)
        };
        let hot = glob::any(&c.hot, &rel);
        scanned_files.push(Scanned { rel, hot, lines: content.lines().count(), scan, extra });
    }
    let generated_tools = tool_names(&skipped_by);
    if let Some((base, _)) = &changed {
        inventory.note.push_str(&format!("; incremental scope (--changed against {base}): {changed_rs} changed .rs file(s)"));
    }
    if generated_skipped > 0 {
        inventory.note.push_str(&format!("; {generated_skipped} generated binding file(s) skipped (left to {generated_tools})"));
    }
    // Drop test-only files now that every out-of-line `#[cfg(test)] mod` is known.
    let (target_roots, uncertain_targets) = production_roots(&c.root, &cargo_manifests, &scanned_files);
    if uncertain_targets {
        inventory.note.push_str("; unsupported Cargo target syntax: package sources retained conservatively during test-module filtering; target identity is unverified");
    }
    let test_files = test_module_files(&scanned_files, &target_roots);
    if !c.include_tests {
        let before = scanned_files.len();
        scanned_files.retain(|s| !s.scan.test_only && !test_files.contains(&s.rel));
        test_files_skipped += before - scanned_files.len();
    }
    let mut types: BTreeMap<String, TypeStat> = BTreeMap::new();
    let mut traits: Vec<TraitDecl> = Vec::new();
    let mut trait_decl_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut trait_impls: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut blanket_traits: BTreeSet<String> = BTreeSet::new();
    let mut protected_wrappers: BTreeSet<String> = BTreeSet::new();
    let mut trait_impl_targets: BTreeSet<String> = BTreeSet::new();
    let mut delegating_impls: Vec<DelegatingImpl> = Vec::new();
    let mut gate_hits = Vec::new();
    let (mut scanned, mut lines) = (0usize, 0usize);
    for s in scanned_files {
        scanned += 1;
        lines += s.lines;
        if s.lines > c.max_file_lines {
            findings.push(rules::finding("large_file", Confidence::Syntactic).at(&s.rel, 1).hot(s.hot).evidence(format!("{} lines (threshold {})", s.lines, c.max_file_lines)));
        }
        findings.extend(s.extra);
        gate_hits.extend(s.scan.gate_hits);
        for mut f in s.scan.findings {
            f.hot = s.hot;
            findings.push(f);
        }
        for (name, t) in s.scan.types {
            let e = types.entry(name).or_default();
            if t.fields > 0 || e.file.is_empty() {
                e.file = t.file;
                e.line = t.line;
            }
            e.fields = e.fields.max(t.fields);
            e.inherent_methods += t.inherent_methods;
            e.impl_blocks += t.impl_blocks;
        }
        for tr in s.scan.traits {
            *trait_decl_counts.entry(tr.name.clone()).or_insert(0) += 1;
            traits.push(tr);
        }
        for ti in s.scan.trait_impls {
            if ti.blanket {
                blanket_traits.insert(ti.trait_name.clone());
            }
            trait_impls.entry(ti.trait_name).or_default().push(ti.target_name);
        }
        protected_wrappers.extend(s.scan.protected_wrappers);
        trait_impl_targets.extend(s.scan.trait_impl_targets);
        delegating_impls.extend(s.scan.delegating_impls);
    }
    // Crate-wide single-impl and wrapper checks require the full source set; skip under `--changed`.
    if changed.is_none() {
        for tr in traits {
            if !tr.internal || !tr.has_methods || tr.has_supertraits || blanket_traits.contains(&tr.name) || trait_decl_counts.get(&tr.name).copied().unwrap_or(0) != 1 {
                continue;
            }
            if let Some(impls) = trait_impls.get(&tr.name) {
                if impls.len() == 1 {
                    let hot = glob::any(&c.hot, &tr.file);
                    let mut f = rules::finding("single_impl_trait", Confidence::Syntactic)
                        .at(&tr.file, tr.line)
                        .hot(hot)
                        .evidence(format!("internal trait `{}` has one concrete impl (`{}`) in scope", tr.name, impls[0]));
                    f.message = format!("{} — `{}` (only impl: `{}`)", f.message, tr.name, impls[0]);
                    findings.push(f);
                }
            }
        }
        for d in delegating_impls {
            if protected_wrappers.contains(&d.type_name) || trait_impl_targets.contains(&d.type_name) {
                continue;
            }
            if let Some(stat) = types.get(&d.type_name) {
                if stat.fields > 1 || stat.inherent_methods > d.method_count {
                    continue;
                }
            }
            let hot = glob::any(&c.hot, &d.file);
            let mut f = rules::finding("delegating_wrapper", Confidence::Syntactic)
                .at(&d.file, d.line)
                .hot(hot)
                .evidence(format!("`{}` forwards {} inherent methods 1:1 to `self.{}`", d.type_name, d.method_count, d.field_name));
            f.message = format!("{} — `{}` -> `self.{}` ({} methods)", f.message, d.type_name, d.field_name, d.method_count);
            findings.push(f);
        }
    }
    for (name, t) in types {
        if t.fields > c.max_fields || t.inherent_methods > c.max_methods {
            let hot = glob::any(&c.hot, &t.file);
            // Many fields with few methods is a data record (options, DTO), not a God object.
            let record = t.inherent_methods <= 5 && t.inherent_methods <= c.max_methods;
            let mut f = rules::finding("large_type", Confidence::Syntactic).at(&t.file, t.line).hot(hot).evidence(format!(
                "{} fields, {} inherent methods across {} impl blocks (thresholds {} fields / {} methods; same-named types in different modules are merged)",
                t.fields, t.inherent_methods, t.impl_blocks, c.max_fields, c.max_methods
            ));
            if record {
                f.severity = Severity::Info;
                f.message = format!("Wide data type `{name}` (many fields, few methods: likely a record)");
            } else {
                f.message = format!("Large type `{name}` (God-object candidate)");
            }
            findings.push(f);
        }
    }
    for f in &mut findings {
        adjust_for_profile(c.profile, f);
    }
    let engine = match (use_ast, fallbacks) {
        (false, _) => "heuristic",
        (true, 0) => "ast",
        (true, _) => "ast+heuristic-fallback",
    };
    Ok(ScanResult {
        files_scanned: scanned,
        lines_scanned: lines,
        engine,
        findings,
        test_files_skipped,
        dirs_skipped: inventory.dirs_skipped,
        scope_note: inventory.note,
        cargo_manifests,
        gate_hits,
        generated_skipped,
        generated_tools,
    })
}

#[cfg(feature = "ast")]
fn ast_scan(c: &ScanConfig, rel: &str, content: &str) -> Result<FileScan, String> {
    ast::scan_with_tests(rel, content, c.max_fn_lines, c.include_tests)
}

#[cfg(not(feature = "ast"))]
fn ast_scan(_: &ScanConfig, _: &str, _: &str) -> Result<FileScan, String> {
    Err("AST engine not compiled in".into())
}

/// Counts tests and asserts in one file. Files under `tests/` or `benches/` are test code
/// throughout; elsewhere only `#[cfg(test)]`/`#[test]` items are.
#[cfg(feature = "ast")]
pub fn count_tests(rel: &str, content: &str) -> Result<TestCounts, String> {
    ast::count_tests(content, is_test_path(rel))
}

#[cfg(not(feature = "ast"))]
pub fn count_tests(_: &str, _: &str) -> Result<TestCounts, String> {
    Err("AST engine not compiled in".into())
}

/// The file forbids `unsafe_code` at module level.
#[cfg(feature = "ast")]
pub fn forbids_unsafe(content: &str) -> Result<bool, String> {
    ast::forbids_unsafe(content)
}

#[cfg(not(feature = "ast"))]
pub fn forbids_unsafe(_: &str) -> Result<bool, String> {
    Err("AST engine not compiled in".into())
}

/// The test vocabulary of one file (see [`TestTerms`]).
#[cfg(feature = "ast")]
pub fn test_terms(rel: &str, content: &str) -> Result<TestTerms, String> {
    ast::test_terms(content, is_test_path(rel))
}

#[cfg(not(feature = "ast"))]
pub fn test_terms(_: &str, _: &str) -> Result<TestTerms, String> {
    Err("AST engine not compiled in".into())
}

/// Profile-specific emphasis (SKILL.md §0). Never raises anything to `Blocker`.
pub fn adjust_for_profile(p: Profile, f: &mut Finding) {
    let raise = |f: &mut Finding| {
        if f.severity < Severity::High {
            f.severity = match f.severity {
                Severity::Info => Severity::Medium,
                _ => Severity::High,
            };
        }
    };
    // Per-iteration cost only matters on a known hot path (SKILL.md: no blanket bans).
    if f.hot && f.severity == Severity::Info && matches!(f.rule.as_str(), "allocation_in_loop" | "clone_in_loop" | "await_in_loop") {
        f.severity = Severity::Medium;
    }
    match (p, f.rule.as_str()) {
        // A service profile cannot establish missing admission/backlog bounds.
        // These signals remain medium until a reviewer inspects the mechanism.
        (Profile::Library, "unwrap_in_non_test" | "panic_in_library" | "process_exit") => raise(f),
        (Profile::Ffi, "unsafe_impl" | "transmute" | "unsafe_keyword") => raise(f),
        (Profile::Prototype, _) if f.category == Category::Quality && f.severity == Severity::Medium => f.severity = Severity::Info,
        _ => {}
    }
}

#[cfg(test)]
mod generated_tests {
    use super::*;

    fn crate_with(name: &str, manifest: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-ext-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Cargo.toml"), manifest).unwrap();
        dir
    }

    #[test]
    fn extension_crate_detects_pyo3_and_napi() {
        let pkg = "[package]\nname = \"x\"\n";
        let cases = [
            ("line", format!("{pkg}[dependencies]\npyo3 = {{ version = \"0.22\", features = [\"extension-module\"] }}\n"), true),
            ("table", format!("{pkg}[dependencies.pyo3]\nversion = \"0.22\"\nfeatures = [\"extension-module\"]\n"), true),
            ("table-with-comment", format!("{pkg}[dependencies.pyo3] # host bindings\nversion = \"0.22\"\nfeatures = [\"extension-module\"]\n"), true),
            ("napi", format!("{pkg}[dependencies]\nnapi = \"2\"\nnapi-derive = \"2\"\n"), true),
            ("napi-table", format!("{pkg}[dependencies.napi]\nversion = \"2\"\n"), true),
            ("maturin", format!("{pkg}[dependencies]\npyo3 = \"0.22\"\n[features]\nextension-module = [\"pyo3/extension-module\"]\n"), true),
            ("maturin-multiline", format!("{pkg}[dependencies]\npyo3 = \"0.22\"\n[features]\ndefault = []\npython = [\n    \"pyo3/extension-module\",\n]\n"), true),
            ("feature-without-pyo3", format!("{pkg}[dependencies]\nserde = \"1\"\n[features]\nextension-module = [\"pyo3/extension-module\"]\n"), false),
            ("plain-pyo3", format!("{pkg}[dependencies]\npyo3 = \"0.22\"\n"), false),
            ("table-then-other", format!("{pkg}[dependencies.pyo3]\nversion = \"0.22\"\n[dependencies.serde]\nfeatures = [\"extension-module\"]\n"), false),
            ("commented", format!("{pkg}[dependencies]\n# pyo3 = {{ features = [\"extension-module\"] }}\n"), false),
            ("neither", format!("{pkg}[dependencies]\nserde = \"1\"\n"), false),
        ];
        for (name, manifest, expected) in cases {
            let dir = crate_with(name, &manifest);
            assert_eq!(extension_crate(&dir), expected, "{name}");
            let _ = fs::remove_dir_all(&dir);
        }
        assert!(!extension_crate(Path::new("does-not-exist")));
    }

    #[test]
    fn tools_are_named_in_order() {
        use GeneratedBy::*;
        assert_eq!(tool_names(&[FastAnything]), "fast-anything verify");
        assert_eq!(tool_names(&[FastAnything, RustAnything]), "rust-anything gate and fast-anything verify");
    }
}
