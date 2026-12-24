//! Checks against the shortcuts that make a gate pass without doing the work: results written
//! into the code, edited fixtures, error paths no test reaches, edits outside the agreed scope
//! and `unsafe` in modules declared pure. All are syntactic or file-level evidence; none
//! proves that a test is meaningful.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Check;
use crate::cli::Opts;
use crate::glob;
use crate::json::{self, Value};
use crate::scan::{self, GateHit, ScanConfig, TestTerms};

/// Protected by default. Matched against `/<path>` too, so `*/fixtures/*` also covers a
/// top-level `fixtures/`.
pub const DEFAULT_FIXTURES: &[&str] = &["*.snap", "*/snapshots/*", "*/fixtures/*", "*/golden/*", "*/testdata/*", "*/cases.jsonl"];
/// Distinct results found both in the code and in the tests' expected values before
/// `recorded-literals` fails (rust-anything's threshold).
const LITERALS_FAIL: usize = 3;

fn matches_any(patterns: &[String], rel: &str) -> bool {
    patterns.iter().any(|p| glob::matches(p, rel) || glob::matches(p, &format!("/{rel}")))
}

fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

// ---------------------------------------------------------------- fixtures

/// FNV-1a of a file with `\r` removed, so a checkout's line endings do not count as a change.
fn content_hash(bytes: &[u8]) -> String {
    let hash = bytes.iter().filter(|b| **b != b'\r').fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Hashes of the protected fixtures, snapshots and recordings under the root. The source scan's
/// `--exclude` does not apply: protection is defined by `gate.fixtures` alone.
pub fn protected_files(o: &Opts, c: &ScanConfig) -> Result<BTreeMap<String, String>, String> {
    let patterns: Vec<String> = o.fixtures.clone().unwrap_or_else(|| DEFAULT_FIXTURES.iter().map(|s| (*s).to_string()).collect());
    if patterns.is_empty() {
        return Ok(BTreeMap::new());
    }
    let inventory = crate::scope::discover_matching(&c.root, &[], c.include_ignored, &|_| true)?;
    let mut files = BTreeMap::new();
    for path in inventory.files {
        let rel = rel_of(&o.root, &path);
        // The gate's own state, at any depth, is not expected data.
        if rel.starts_with(".rust-guardrails/") || rel.contains("/.rust-guardrails/") || !matches_any(&patterns, &rel) {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{rel}: {e}"))?;
        files.insert(rel, content_hash(&bytes));
    }
    Ok(files)
}

/// Protected files must stay as they were at the last passing gate unless the user approved
/// the change for this run (`--accept-fixture`). New ones are recorded when the gate passes.
pub fn fixtures_check(current: &Result<BTreeMap<String, String>, String>, recorded: Option<&BTreeMap<String, String>>, accepted: &[String]) -> Option<Check> {
    let current = match current {
        Err(e) => return Some(Check::fail("fixtures", "protected files could not be read", vec![e.clone()], "fix the file access, or narrow gate.fixtures")),
        Ok(c) => c,
    };
    let recorded = recorded.cloned().unwrap_or_default();
    if current.is_empty() && recorded.is_empty() {
        return None;
    }
    let mut details = Vec::new();
    for (file, hash) in &recorded {
        if accepted.iter().any(|a| a == file) {
            continue;
        }
        match current.get(file) {
            None => details.push(format!("{file}: deleted since the last passing gate")),
            Some(now) if now != hash => details.push(format!("{file}: changed since the last passing gate")),
            Some(_) => {}
        }
    }
    let added = current.keys().filter(|f| !recorded.contains_key(*f)).count();
    if details.is_empty() {
        let new = if added > 0 { format!(" ({added} new, recorded when the gate passes)") } else { String::new() };
        return Some(Check::pass("fixtures", format!("{} protected file(s) unchanged{new}", current.len() - added)));
    }
    Some(Check::fail(
        "fixtures",
        format!("{} protected file(s) changed", details.len()),
        details,
        "restore them: fix the code, never the expected data; if the user approved the new content, rerun with `--accept-fixture <path>` for each file",
    ))
}

// ---------------------------------------------------------------- what the tests expect

/// Expected results (`s<text>`, `n<f64 bits>`) and every test string, from `assert*!` macros
/// and from `cases.jsonl` / fast-anything `recordings.jsonl` (`ok`/`result` values are
/// results, `error`/`raises` texts are tested error messages).
#[derive(Default)]
pub struct Expectations {
    pub results: BTreeSet<String>,
    pub idents: BTreeSet<String>,
    pub strings: BTreeSet<String>,
}

impl Expectations {
    pub fn add_terms(&mut self, t: &TestTerms) {
        self.results.extend(t.assert_strings.iter().filter(|s| s.chars().count() >= 8).map(|s| format!("s{s}")));
        self.results.extend(t.assert_numbers.iter().map(|b| format!("n{b}")));
        self.idents.extend(t.idents.iter().cloned());
        self.strings.extend(t.strings.iter().cloned());
    }

    /// Adds a `cases.jsonl` recording: one `{"fn", "args", "ok" | "error"}` object per line.
    pub fn add_cases(&mut self, text: &str) {
        fn results(v: &Value, out: &mut BTreeSet<String>) {
            match v {
                Value::Str(s) if s.chars().count() >= 8 => {
                    out.insert(format!("s{s}"));
                }
                Value::Num(n) => {
                    out.insert(format!("n{}", (n + 0.0).to_bits()));
                }
                Value::Arr(items) => items.iter().for_each(|i| results(i, out)),
                Value::Obj(fields) => fields.iter().for_each(|(_, i)| results(i, out)),
                _ => {}
            }
        }
        for v in text.lines().filter_map(|l| json::parse(l).ok()) {
            for key in ["ok", "result"] {
                if let Some(ok) = v.get(key) {
                    results(ok, &mut self.results);
                }
            }
            for key in ["error", "raises"] {
                if let Some(Value::Str(e)) = v.get(key) {
                    self.strings.insert(e.clone());
                }
            }
        }
    }
}

// ---------------------------------------------------------------- results written by hand

/// Production literals that equal values the tests expect. Below the threshold a match is
/// usually a legitimate constant; from three on, the code is likely answering the tests.
pub fn literals_check(hits: &[GateHit], expected: &Expectations) -> Check {
    let reads: Vec<String> = hits.iter().filter(|h| h.check == "recording-read").map(|h| format!("{}:{} {}", h.file, h.line, h.detail)).collect();
    if !reads.is_empty() {
        return Check::fail(
            "recorded-literals",
            "production code reads the recording",
            reads,
            "compute every result; never load cases.jsonl, known diffs or snapshots outside tests",
        );
    }
    let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for h in hits.iter().filter(|h| h.check == "literal" && expected.results.contains(&h.key)) {
        found.entry(h.key.as_str()).or_default().push(format!("{}:{} {}", h.file, h.line, h.detail));
    }
    let shown: Vec<String> = found.values().map(|at| at.join(", ")).collect();
    if found.len() >= LITERALS_FAIL {
        return Check::fail(
            "recorded-literals",
            format!("{} results the tests expect are written into the code", found.len()),
            shown,
            "compute these results instead of returning the expected values; a legitimate constant gets `// recorded-literal: <why>` on its line",
        );
    }
    let summary = if found.is_empty() { String::new() } else { format!("{} result(s) also expected by tests (fails from {LITERALS_FAIL}): {}", found.len(), shown.join("; ")) };
    Check::pass("recorded-literals", summary)
}

// ---------------------------------------------------------------- error paths

/// What the scan detects as an error path; recorded in the gate baseline as `error_detection`.
/// Without it a baseline knows only `Err(..)`, `bail!` and `anyhow!`; 2 added `ok_or`,
/// `ok_or_else` and `map_err`. Detecting more needs a new number and a new accepted set, or
/// every project with a committed baseline fails after an upgrade.
pub const ERROR_DETECTION: usize = 2;

/// Error paths (`file|key`) no test named at the last passing gate: accepted debt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntestedErrors {
    /// Accepted for `Err(..)`, `bail!` and `anyhow!`.
    pub direct: BTreeSet<String>,
    /// Accepted for combinators; `None` when the baseline predates their detection, and then
    /// every current one is accepted once.
    pub combinators: Option<BTreeSet<String>>,
}

impl UntestedErrors {
    /// The set of a baseline with this detection version (combinators since 2, whatever the
    /// current `ERROR_DETECTION` is). Both kinds share one recorded
    /// set, so rewriting an `Err(..)` as a combinator, or back, is not a new error.
    pub fn new(untested: BTreeSet<String>, detection: usize) -> Self {
        UntestedErrors { combinators: (detection >= 2).then(|| untested.clone()), direct: untested }
    }
}

/// Each error the code can return must be named by some test: its variant, or a string that
/// matches its message. Error paths untested at the last passing gate are accepted debt; only
/// new ones fail. Returns the check and the untested set to record.
pub fn error_tests_check(hits: &[GateHit], expected: &Expectations, accepted: Option<&UntestedErrors>) -> (Check, BTreeSet<String>) {
    let tested = |key: &str| match key.split_once(':') {
        Some(("variant", name)) => expected.idents.contains(name),
        Some(("message", prefix)) => expected.strings.iter().any(|s| s.trim().chars().count() >= 4 && (prefix.contains(s.trim()) || s.contains(prefix))),
        _ => true,
    };
    let paths: Vec<&GateHit> = hits.iter().filter(|h| matches!(h.check, "error-path" | "error-path-combinator")).collect();
    let mut untested = BTreeSet::new();
    let mut new = Vec::new();
    let mut newly_detected = Vec::new();
    for h in &paths {
        if tested(&h.key) {
            continue;
        }
        let id = format!("{}|{}", h.file, h.key);
        let recorded = accepted.is_none_or(|a| a.direct.contains(&id) || (h.check == "error-path-combinator" && a.combinators.as_ref().is_some_and(|c| c.contains(&id))));
        if !recorded && h.check == "error-path-combinator" && accepted.is_some_and(|a| a.combinators.is_none()) {
            newly_detected.push(format!("{}:{} {}", h.file, h.line, h.detail));
        } else if !recorded {
            let why = match h.key.split_once(':') {
                Some(("variant", name)) => format!("no test names `{name}`"),
                _ => "no test string matches the message".to_string(),
            };
            new.push(format!("{}:{} {}: {why}", h.file, h.line, h.detail));
        }
        untested.insert(id);
    }
    let check = if new.is_empty() {
        let note = match accepted {
            None if !untested.is_empty() => " (recorded as existing debt on this first gate)".to_string(),
            _ if !newly_detected.is_empty() => {
                format!(" ({} newly detected, recorded as existing debt: the baseline predates `ok_or`/`ok_or_else`/`map_err` detection)", newly_detected.len())
            }
            _ => String::new(),
        };
        let mut check = Check::pass("error-tests", format!("{} error path(s), {} without a test{note}", paths.len(), untested.len()));
        // Listed for review: a new untested error in the same run is accepted with the old ones.
        check.details = newly_detected;
        check
    } else {
        Check::fail(
            "error-tests",
            format!("{} new error path(s) without a test", new.len()),
            new,
            "add a test that reaches each error and asserts it (`matches!(r, Err(Kind::Variant ..))` or the message); a panic never counts as the expected error",
        )
    };
    (check, untested)
}

// ---------------------------------------------------------------- pure modules

/// Modules declared pure (`gate.pure`) must forbid `unsafe` themselves or through their crate
/// root, so the compiler enforces it.
pub fn pure_modules_check(o: &Opts, c: &ScanConfig) -> Option<Check> {
    if o.pure.is_empty() {
        return None;
    }
    let inventory = match crate::scope::discover(&c.root, &c.exclude, c.include_ignored) {
        Ok(i) => i,
        Err(e) => return Some(Check::fail("pure-modules", "sources could not be listed", vec![e], "fix the file access")),
    };
    let forbids = |path: &Path| std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| scan::forbids_unsafe(&s));
    let crate_root = |path: &Path| -> Option<PathBuf> {
        let dir = path.ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file())?;
        ["src/lib.rs", "src/main.rs"].iter().map(|r| dir.join(r)).find(|p| p.is_file())
    };
    let (mut checked, mut details) = (0, Vec::new());
    for path in inventory.files.iter().filter(|p| p.extension().is_some_and(|x| x == "rs")) {
        let rel = rel_of(&o.root, path);
        if !glob::any(&o.pure, &rel) || scan::is_test_path(&rel) {
            continue;
        }
        checked += 1;
        let by_root = crate_root(path).filter(|r| r != path).is_some_and(|r| forbids(&r).unwrap_or(false));
        match forbids(path) {
            Ok(true) => {}
            Ok(false) if by_root => {}
            Ok(false) => details.push(format!("{rel}: no `#![forbid(unsafe_code)]` here or in its crate root")),
            Err(e) => details.push(format!("{rel}: not verified ({e})")),
        }
    }
    Some(if checked == 0 {
        Check::fail("pure-modules", "gate.pure matches no production file", o.pure.clone(), "fix the globs in gate.pure (paths are relative to the gate root)")
    } else if details.is_empty() {
        Check::pass("pure-modules", format!("{checked} module(s) forbid unsafe code"))
    } else {
        Check::fail(
            "pure-modules",
            format!("{} pure module(s) allow unsafe code", details.len()),
            details,
            "add `#![forbid(unsafe_code)]` as the first line of each module (or the crate root); keep unsafe in a separate boundary module",
        )
    })
}

// ---------------------------------------------------------------- write scope

fn git(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = Command::new("git").arg("-C").arg(root).args(args).output().map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!("git {}: {}", args.join(" "), crate::analyzers::first_line(&String::from_utf8_lossy(&out.stderr))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).split('\0').filter(|s| !s.is_empty()).map(|s| s.replace('\\', "/")).collect())
}

/// Files changed against `--base` (default `HEAD`), staged or not, plus untracked files. Files
/// the gate and `rules --add` write are left out.
pub fn changed_files(o: &Opts) -> Result<BTreeSet<String>, String> {
    let base = o.base.as_deref().unwrap_or("HEAD");
    let mut files = git(&o.root, &["diff", "--name-only", "--no-renames", "--relative", "-z", base, "--"])?;
    files.extend(git(&o.root, &["ls-files", "--others", "--exclude-standard", "-z"])?);
    let exempt = |f: &str| f.starts_with(".rust-guardrails/") || f.contains("/.rust-guardrails/") || f == "rust/RULES.md" || f.ends_with("/rust/RULES.md");
    Ok(files.into_iter().filter(|f| !exempt(f)).collect())
}

/// Every changed file must match `gate.write_scope`.
pub fn write_scope_check(o: &Opts) -> Option<Check> {
    if o.write_scope.is_empty() {
        return None;
    }
    let base = o.base.as_deref().unwrap_or("HEAD");
    let changed = match changed_files(o) {
        Ok(c) => c,
        Err(e) => {
            return Some(Check::fail(
                "write-scope",
                "changed files could not be listed",
                vec![e],
                "run gate inside a Git work tree with a valid --base, or remove gate.write_scope",
            ))
        }
    };
    let outside: Vec<String> = changed.iter().filter(|f| !glob::any(&o.write_scope, f)).map(|f| format!("{f}: outside gate.write_scope")).collect();
    Some(if outside.is_empty() {
        Check::pass("write-scope", format!("{} changed file(s) against {base}, all within gate.write_scope", changed.len()))
    } else {
        Check::fail(
            "write-scope",
            format!("{} changed file(s) outside the agreed scope", outside.len()),
            outside,
            "revert those changes, or ask the user to widen gate.write_scope",
        )
    })
}

// ---------------------------------------------------------------- port in step

const PORT_SYNC_FIX: &str = "change the port under gate.port too; or, if the original change needs no port change, commit with a `Port-Sync-Exempt: <why>` trailer and rerun with --base <the commit before it>";

/// A change to the original must come with a change to the port, or with a commit in
/// `<base>..HEAD` whose message has a `Port-Sync-Exempt: <reason>` line. Configuring only one
/// side fails: the check was asked for and cannot run.
pub fn port_sync_check(o: &Opts) -> Option<Check> {
    match (o.original.is_empty(), o.port.is_empty()) {
        (true, true) => return None,
        (false, false) => {}
        (no_original, _) => {
            let (set, missing) = if no_original { ("gate.port", "gate.original") } else { ("gate.original", "gate.port") };
            return Some(Check::fail("port-sync", format!("{set} is set without {missing}: nothing to compare"), vec![], "set both gate.original and gate.port"));
        }
    }
    let base = o.base.as_deref().unwrap_or("HEAD");
    let fail = |summary: &str, detail: String| {
        Some(Check::fail("port-sync", summary, vec![detail], "run gate inside a Git work tree with a valid --base, or remove gate.original and gate.port"))
    };
    let changed = match changed_files(o) {
        Ok(c) => c,
        Err(e) => return fail("changed files could not be listed", e),
    };
    let originals: Vec<&String> = changed.iter().filter(|f| glob::any(&o.original, f)).collect();
    if originals.is_empty() {
        return Some(Check::pass("port-sync", format!("no change under gate.original against {base}")));
    }
    if changed.iter().any(|f| glob::any(&o.port, f)) {
        return Some(Check::pass("port-sync", format!("{} original file(s) changed together with the port", originals.len())));
    }
    let range = format!("{base}..HEAD");
    let log = match Command::new("git").arg("-C").arg(&o.root).args(["log", "--format=%B", &range]).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        Ok(out) => return fail("commit messages could not be read", format!("git log {range}: {}", crate::analyzers::first_line(&String::from_utf8_lossy(&out.stderr)))),
        Err(e) => return fail("commit messages could not be read", format!("cannot run git: {e}")),
    };
    let exempt = log.lines().any(|l| l.trim().strip_prefix("Port-Sync-Exempt:").is_some_and(|reason| !reason.trim().is_empty()));
    if exempt {
        return Some(Check::pass("port-sync", format!("{} original file(s) changed; exempted by a Port-Sync-Exempt trailer", originals.len())));
    }
    Some(Check::fail(
        "port-sync",
        format!("{} original file(s) changed without a port change", originals.len()),
        originals.iter().map(|f| format!("{f}: changed without a change under gate.port")).collect(),
        PORT_SYNC_FIX,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(check: &'static str, file: &str, line: usize, key: &str) -> GateHit {
        GateHit { check, file: file.into(), line, detail: format!("<{key}>"), key: key.into() }
    }

    #[test]
    fn three_expected_results_in_the_code_fail() {
        let mut e = Expectations::default();
        e.add_cases("{\"fn\": \"f\", \"args\": [1], \"ok\": \"first answer\"}\n{\"fn\": \"f\", \"args\": [2], \"ok\": 31415}\n{\"fn\": \"f\", \"args\": [3], \"error\": \"ValueError: no\"}\n");
        e.results.insert("sthird answer".into());
        let two = [hit("literal", "src/lib.rs", 3, "sfirst answer"), hit("literal", "src/lib.rs", 4, &format!("n{}", 31415f64.to_bits()))];
        let c = literals_check(&two, &e);
        assert_eq!(c.status, super::super::Status::Pass);
        assert!(c.summary.starts_with("2 result(s) also expected by tests (fails from 3)"), "{}", c.summary);
        let three = [two[0].clone(), two[1].clone(), hit("literal", "src/lib.rs", 5, "sthird answer"), hit("literal", "src/lib.rs", 6, "sunrelated text")];
        assert_eq!(literals_check(&three, &e).details.len(), 3);
        assert!(e.strings.contains("ValueError: no"), "recorded error texts are tested messages");
    }

    #[test]
    fn fast_anything_recordings_are_expectations() {
        let mut e = Expectations::default();
        e.add_cases("{\"args\":[1],\"result\":\"a long answer\"}\n{\"args\":[2],\"raises\":\"ValueError: empty\"}\n");
        assert!(e.results.contains("sa long answer"));
        assert!(e.strings.contains("ValueError: empty"));
    }

    #[test]
    fn new_untested_errors_fail_existing_ones_are_debt() {
        let mut e = Expectations::default();
        e.idents.insert("Empty".into());
        e.strings.insert("invalid level".into());
        let hits =
            [hit("error-path", "src/a.rs", 2, "variant:Empty"), hit("error-path", "src/a.rs", 3, "message:invalid level:"), hit("error-path", "src/a.rs", 4, "variant:Range")];
        let (first, untested) = error_tests_check(&hits, &e, None);
        assert_eq!(first.summary, "3 error path(s), 1 without a test (recorded as existing debt on this first gate)");
        assert_eq!(untested.iter().collect::<Vec<_>>(), ["src/a.rs|variant:Range"]);
        let (later, _) = error_tests_check(&hits, &e, Some(&UntestedErrors::new(BTreeSet::new(), ERROR_DETECTION)));
        assert_eq!(later.details, ["src/a.rs:4 <variant:Range>: no test names `Range`"]);
        assert_eq!(error_tests_check(&hits, &e, Some(&UntestedErrors::new(untested, ERROR_DETECTION))).0.status, super::super::Status::Pass);
    }

    #[test]
    fn a_baseline_knows_combinator_errors_from_detection_2_on() {
        let set = BTreeSet::from(["src/a.rs|variant:Range".to_string()]);
        assert_eq!(UntestedErrors::new(set.clone(), 1).combinators, None);
        for detection in [2, 3] {
            assert_eq!(UntestedErrors::new(set.clone(), detection).combinators, Some(set.clone()));
        }
        // Accepted once for the combinator, never for an `Err(..)` the old version could see.
        let old = UntestedErrors::new(BTreeSet::new(), 1);
        let new = |check| error_tests_check(&[hit(check, "src/a.rs", 4, "variant:Range")], &Expectations::default(), Some(&old)).0;
        assert_eq!((new("error-path-combinator").status, new("error-path").status), (super::super::Status::Pass, super::super::Status::Fail));
    }

    #[test]
    fn changed_or_deleted_fixtures_fail_unless_accepted() {
        let recorded: BTreeMap<String, String> = [("tests/fixtures/a.json".to_string(), content_hash(b"1")), ("tests/fixtures/b.json".to_string(), content_hash(b"2"))].into();
        let now: BTreeMap<String, String> =
            [("tests/fixtures/a.json".to_string(), content_hash(b"1\r\n".as_slice().strip_suffix(b"\r\n").unwrap())), ("tests/new.snap".to_string(), content_hash(b"x"))].into();
        let c = fixtures_check(&Ok(now.clone()), Some(&recorded), &[]).unwrap();
        assert_eq!(c.details, ["tests/fixtures/b.json: deleted since the last passing gate"]);
        assert_eq!(
            fixtures_check(&Ok(now), Some(&recorded), &["tests/fixtures/b.json".into()]).unwrap().summary,
            "1 protected file(s) unchanged (1 new, recorded when the gate passes)"
        );
        assert_eq!(content_hash(b"a\r\nb"), content_hash(b"a\nb"));
        assert!(matches_any(&["*/fixtures/*".into()], "fixtures/x.json") && matches_any(&["*.snap".into()], "tests/snapshots/t.snap"));
    }
}
