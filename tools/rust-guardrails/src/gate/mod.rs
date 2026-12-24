//! `gate`: the executable definition of "done" for a change. Each check prints one
//! line; a failing check adds its first details and a `fix:` line, and a passing check
//! shows details it carries (what it left to another tool). The checks enforce what the
//! skill otherwise asks for in prose: formatted code, Clippy clean with `-D warnings`,
//! passing tests, no fewer tests, asserts or strong asserts than the last passing gate, no
//! `todo!`/`unimplemented!`, no unjustified panics in `Result` functions and no
//! undocumented `unsafe`; `integrity` adds the checks against gate shortcuts and `tools`
//! those for repositories shared with rust-anything and fast-anything.
//!
//! `fmt`, `clippy` and `test` BUILD and RUN the project. The gate writes only inside
//! `ROOT/.rust-guardrails/`: the test-count baseline after a passing gate, and a local
//! run history (git-ignored there) that detects when changes stop reducing failures.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::analyzers::{cargo, first_line, relativize};
use crate::cli::{Opts, TestRunner};
use crate::discovery::{self, Project};
use crate::json::{self, obj, Value};
use crate::scan::{self, ScanConfig, TestCounts};

mod integrity;
mod tools;

use integrity::UntestedErrors;

/// Printed when the gate root is a fast-anything port or a rust-anything bridge crate.
const CROSS_TOOL_NOTE: &str =
    "cross-tool: port-overlap and fast-anything-sync do not run inside a port crate; when rust-anything and fast-anything are both used, `rust-guardrails gate <repository root>` must pass too";

/// Checks `--skip` may omit. Source checks are cheap and cannot be skipped.
pub const SKIPPABLE: &[&str] = &["fmt", "clippy", "test"];

const SYNTACTIC: [(&str, &str); 3] = [
    ("unfinished", "implement the path or return an explicit error; todo!/unimplemented! panic when reached"),
    ("panic-in-result-fn", "propagate with `?` into the fn's error type; if failure is truly impossible, add `// INFALLIBLE: <why>` on the line or above the statement"),
    ("unsafe-docs", "add `// SAFETY: <invariant that makes it sound>` above the unsafe block/impl, or a `/// # Safety` section on the unsafe fn"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Pass,
    Fail,
    Skip,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "FAIL",
            Status::Skip => "skip",
        }
    }
}

struct Check {
    id: &'static str,
    status: Status,
    summary: String,
    details: Vec<String>,
    fix: Option<String>,
}

impl Check {
    fn pass(id: &'static str, summary: impl Into<String>) -> Self {
        Check { id, status: Status::Pass, summary: summary.into(), details: vec![], fix: None }
    }
    fn fail(id: &'static str, summary: impl Into<String>, details: Vec<String>, fix: impl Into<String>) -> Self {
        Check { id, status: Status::Fail, summary: summary.into(), details, fix: Some(fix.into()) }
    }
}

pub fn run(o: &Opts, scan_config: &ScanConfig) -> Result<i32, String> {
    let baseline_path = o.gate_baseline.clone().unwrap_or_else(|| o.root.join(".rust-guardrails").join("gate-baseline.json"));
    // Read before anything runs: an unreadable baseline is an error, never a fresh start.
    // The committed version counts too, so editing or deleting the working copy cannot lower
    // what the gate requires; accepting less means committing a changed baseline.
    let previous = Baseline::merge(Baseline::read(&baseline_path)?, Baseline::read_head(&baseline_path));
    // Before the checks: an edit made while they run is not covered by their result.
    let sources = source_hash(&o.root, &scan_config.exclude, scan_config.include_ignored);
    let scan_res = scan::run(scan_config)?;
    let projects = discovery::projects(&o.root, &scan_res.cargo_manifests)?;
    let mut checks = Vec::new();
    for id in SKIPPABLE {
        checks.push(if o.skip.iter().any(|s| s == id) {
            Check { id, status: Status::Skip, summary: "--skip".into(), details: vec![], fix: None }
        } else if projects.is_empty() {
            Check::fail(id, "no Cargo.toml at root or in selected scope", vec![], "run gate on a Cargo package or workspace root")
        } else {
            cargo_check(id, o, &projects)
        });
    }

    let ast = scan::ast_available() && scan_res.engine != "heuristic";
    let unparsed: Vec<String> =
        scan_res.findings.iter().filter(|f| matches!(f.rule.as_str(), "parse_fallback" | "read_error")).map(|f| format!("{}: {}", f.file, f.evidence)).collect();
    checks.push(if !ast {
        Check::fail("source", "AST engine unavailable: syntactic checks did not run", vec![], "build rust-guardrails with default features and without --engine heuristic")
    } else if scan_res.files_scanned == 0 {
        Check::fail("source", "no production Rust sources selected", vec![], "run gate on the crate root; check --exclude")
    } else if !unparsed.is_empty() {
        Check::fail(
            "source",
            format!("{} file(s) not parsed: checks incomplete there", unparsed.len()),
            unparsed,
            "fix the syntax error, or exclude generated files with --exclude",
        )
    } else {
        let generated = match scan_res.generated_skipped {
            0 => String::new(),
            n => format!(" ({n} generated binding file(s) left to {})", scan_res.generated_tools),
        };
        Check::pass("source", format!("{} production files parsed{generated}", scan_res.files_scanned))
    });
    for (id, fix) in SYNTACTIC {
        let hits: Vec<String> = scan_res.gate_hits.iter().filter(|h| h.check == id).map(|h| format!("{}:{} {}", h.file, h.line, h.detail)).collect();
        checks.push(if !ast {
            Check::fail(id, "not verified (AST engine unavailable)", vec![], "build rust-guardrails with default features")
        } else if hits.is_empty() {
            Check::pass(id, "")
        } else {
            Check::fail(id, format!("{} occurrence(s)", hits.len()), hits, fix)
        });
    }
    let tests = if ast { Some(count_tests(o, scan_config)) } else { None };
    let current = tests.as_ref().map(|r| r.as_ref().map(|(files, _)| files.clone()).map_err(Clone::clone));
    checks.push(test_count_check(current.as_ref(), previous.as_ref(), &baseline_path));
    let known = known_diffs_check(&o.root, &projects);
    let known_total = known.as_ref().map(|(_, n)| *n);
    checks.extend(known.map(|(check, _)| check));
    checks.extend(tools::checks(&o.root, &scan_res.cargo_manifests, &scan_config.exclude));
    let protected = integrity::protected_files(o, scan_config);
    checks.extend(integrity::fixtures_check(&protected, previous.as_ref().and_then(|p| p.fixtures.as_ref()), &o.accept_fixtures));
    let mut untested_errors = None;
    match tests.as_ref().map(|r| r.as_ref().map(|(_, expected)| expected)) {
        Some(Ok(expected)) => {
            checks.push(integrity::literals_check(&scan_res.gate_hits, expected));
            let (check, untested) = integrity::error_tests_check(&scan_res.gate_hits, expected, previous.as_ref().and_then(|p| p.untested_errors.as_ref()));
            checks.push(check);
            untested_errors = Some(untested);
        }
        other => {
            let why = if other.is_none() { "AST engine unavailable" } else { "test files could not be read" };
            for id in ["recorded-literals", "error-tests"] {
                checks.push(Check::fail(id, format!("not verified ({why})"), vec![], "see the source and test-count lines"));
            }
        }
    }
    checks.extend(integrity::pure_modules_check(o, scan_config));
    checks.extend(integrity::write_scope_check(o));
    checks.extend(integrity::port_sync_check(o));

    let failed: Vec<&str> = checks.iter().filter(|c| c.status == Status::Fail).map(|c| c.id).collect();
    let skipped: Vec<&str> = checks.iter().filter(|c| c.status == Status::Skip).map(|c| c.id).collect();
    let mut baseline_note = None;
    let mut baseline_written = false;
    if failed.is_empty() {
        if let (Some(Ok(counts)), Ok(fixtures)) = (&current, &protected) {
            let next = Baseline {
                files: counts.clone(),
                rated: counts.keys().cloned().collect(),
                known_diffs: known_total,
                fixtures: Some(fixtures.clone()),
                untested_errors: untested_errors.clone().map(|u| UntestedErrors::new(u, integrity::ERROR_DETECTION)),
            };
            if previous.as_ref() != Some(&next) {
                if o.no_update_baseline {
                    baseline_note = Some(format!("baseline: unchanged (--no-update-baseline; {} not written)", baseline_path.display()));
                } else {
                    next.write(&baseline_path)?;
                    baseline_written = true;
                    baseline_note = Some(format!("baseline: wrote {}", baseline_path.display()));
                }
            }
        }
    }
    let verdict = if !failed.is_empty() {
        format!("gate: FAIL ({})", failed.join(", "))
    } else if !skipped.is_empty() {
        format!("gate: PASS (skipped: {})", skipped.join(", "))
    } else {
        "gate: PASS".to_string()
    };
    // Each failing check counts once per listed location, so fixing one of three findings
    // is progress even when the same checks still fail.
    let failing: usize = checks.iter().filter(|c| c.status == Status::Fail).map(|c| c.details.len().max(1)).sum();
    let attempted: Vec<&str> = checks.iter().filter(|c| c.status != Status::Skip).map(|c| c.id).collect();
    let trend = track(o, scan_config, sources, &attempted.join(","), failing, &verdict, &skipped.join(", "));
    let mut notes: Vec<String> = crate::project_rules::reminder(&o.root).into_iter().collect();
    notes.extend(baseline_note.clone());
    // Inside one tool's crate the other tool's state is out of sight, so those checks never appear.
    if o.root.canonicalize().is_ok_and(|r| r.ancestors().any(|d| scan::is_fast_anything_port(d) || scan::is_rust_anything_bridge(d))) {
        notes.push(CROSS_TOOL_NOTE.to_string());
    }
    if let (Some(now), Some(before)) = (known_total, previous.as_ref().and_then(|p| p.known_diffs)) {
        if now > before {
            notes.push(format!(
                "known-diffs: {} entr{} added since the last passing gate; each is a behavior change the user approved: land it apart from the port or refactor",
                now - before,
                if now - before == 1 { "y" } else { "ies" }
            ));
        }
    }
    if let Some(t) = trend.as_ref().filter(|t| t.stalled) {
        notes.push(format!(
            "stalled: the last {STALL_AFTER} changes did not get below {} failing item(s) (now {failing}); stop editing, show the user what still fails and ask how to proceed",
            t.best_before
        ));
    }
    let stalled = trend.as_ref().is_some_and(|t| t.stalled);
    let limit = if o.explicit.iter().any(|f| f == "--limit") { o.limit } else { 5 };
    let out = match o.format() {
        "json" => to_json(&checks, &verdict, &baseline_path, baseline_written, &notes, stalled, failing),
        "pr" => to_pr_markdown(&checks, &verdict, &notes, limit),
        _ => to_text(&checks, &verdict, &notes, limit),
    };
    crate::emit(o, &out)?;
    Ok(i32::from(!failed.is_empty()))
}

fn to_text(checks: &[Check], verdict: &str, notes: &[String], limit: usize) -> String {
    let mut o = String::new();
    for c in checks {
        let _ = writeln!(o, "{:<4}  {:<18} {}", c.status.as_str(), c.id, c.summary);
        // A pass that names what it left to another tool shows those lines too.
        if c.status == Status::Fail || !c.details.is_empty() {
            for d in c.details.iter().take(limit) {
                let _ = writeln!(o, "      {d}");
            }
            if c.details.len() > limit {
                let _ = writeln!(o, "      ... {} more (--limit N)", c.details.len() - limit);
            }
            if let Some(fix) = &c.fix {
                let _ = writeln!(o, "      fix: {fix}");
            }
        }
    }
    // Trailing spaces of empty summaries are noise for line-oriented readers.
    let mut o: String = o.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    o.push('\n');
    for note in notes {
        let _ = writeln!(o, "{note}");
    }
    let _ = writeln!(o, "{verdict}");
    o
}

fn to_pr_markdown(checks: &[Check], verdict: &str, notes: &[String], limit: usize) -> String {
    let md = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    let badge = if verdict.starts_with("gate: PASS") { "PASS" } else { "FAIL" };
    let mut o = String::new();
    let _ = writeln!(o, "### rust-guardrails gate — {badge}\n");
    let _ = writeln!(o, "| Check | Status | Summary |\n| --- | --- | --- |");
    for c in checks {
        let _ = writeln!(o, "| `{}` | {} | {} |", c.id, c.status.as_str(), md(&c.summary));
    }
    let failed: Vec<&Check> = checks.iter().filter(|c| c.status == Status::Fail).collect();
    if !failed.is_empty() {
        let _ = writeln!(o, "\n#### Action required\n");
        for c in failed {
            let _ = writeln!(o, "- **`{}`** — {}", c.id, md(&c.summary));
            for d in c.details.iter().take(limit) {
                let _ = writeln!(o, "  - `{}`", d.replace('`', "'").replace('\n', " "));
            }
            if c.details.len() > limit {
                let _ = writeln!(o, "  - _... {} more (`--limit N`)_", c.details.len() - limit);
            }
            if let Some(fix) = &c.fix {
                let _ = writeln!(o, "  - fix: `{}`", fix.replace('`', "'"));
            }
        }
    }
    if !notes.is_empty() {
        let _ = writeln!(o, "\n#### Notes\n");
        for n in notes {
            let _ = writeln!(o, "- {}", md(n));
        }
    }
    let _ = writeln!(o, "\n`{verdict}`");
    o
}

fn to_json(checks: &[Check], verdict: &str, baseline_path: &Path, written: bool, notes: &[String], stalled: bool, failing: usize) -> String {
    let checks = checks
        .iter()
        .map(|c| {
            obj([
                ("id", c.id.into()),
                ("status", c.status.as_str().into()),
                ("summary", c.summary.as_str().into()),
                ("details", Value::Arr(c.details.iter().map(|d| d.as_str().into()).collect())),
                ("fix", c.fix.as_deref().map_or(Value::Null, Value::from)),
            ])
        })
        .collect();
    obj([
        ("tool", "rust-guardrails-gate".into()),
        ("schema_version", 1usize.into()),
        ("status", if verdict.starts_with("gate: PASS") { "PASS" } else { "FAIL" }.into()),
        ("verdict", verdict.into()),
        ("failing_items", failing.into()),
        ("stalled", stalled.into()),
        ("notes", Value::Arr(notes.iter().map(|n| n.as_str().into()).collect())),
        ("checks", Value::Arr(checks)),
        ("baseline", obj([("path", baseline_path.to_string_lossy().into_owned().into()), ("written", written.into())])),
    ])
    .to_json()
        + "\n"
}

// ---------------------------------------------------------------- cargo checks

fn nextest_available() -> bool {
    cargo(Path::new(".")).args(["nextest", "--version"]).output().is_ok_and(|o| o.status.success())
}

fn cargo_check(id: &'static str, o: &Opts, projects: &[Project]) -> Check {
    let use_nextest = if id == "test" {
        match o.runner {
            TestRunner::Cargo => false,
            TestRunner::Nextest => {
                if !nextest_available() {
                    return Check::fail(id, "cargo-nextest not installed", vec![], "install cargo-nextest (`cargo install cargo-nextest --locked`) or run with --runner cargo");
                }
                true
            }
            TestRunner::Auto => nextest_available(),
        }
    } else {
        false
    };
    let mut details = Vec::new();
    let mut summaries = Vec::new();
    let mut fixes = Vec::new();
    let mut failed = false;
    let (mut skipped, mut ran) = (Vec::new(), 0usize);
    for project in projects {
        // Commands are printed relative to ROOT so the agent can paste them as-is.
        let manifest = if project.manifest == "Cargo.toml" { String::new() } else { format!(" --manifest-path {}", project.manifest) };
        let prefix = project.manifest.strip_suffix("Cargo.toml").unwrap_or("");
        if let Some(reason) = &project.scope_error {
            failed = true;
            details.push(format!("{}: {reason}", project.manifest));
            continue;
        }
        let extra = o.cargo_args.join(" ");
        let extra = if extra.is_empty() { extra } else { format!(" {extra}") };
        let test_fix = if use_nextest { format!("cargo nextest run{manifest} --workspace{extra}") } else { format!("cargo test{manifest} --workspace{extra}") };
        let (outcome, fix) = match id {
            "fmt" => (fmt(&o.root, project), format!("cargo fmt{manifest} --all")),
            "clippy" => (clippy(project, &o.cargo_args, prefix), format!("cargo clippy{manifest} --workspace --all-targets{extra} -- -D warnings")),
            _ => match test(&o.root, project, &o.cargo_args, o.repeat, use_nextest) {
                Ok(Tested::Skipped(reason)) => {
                    skipped.push(if prefix.is_empty() { reason } else { format!("{}: {reason}", prefix.trim_end_matches('/')) });
                    continue;
                }
                Ok(Tested::Ran(summary)) => (Ok(summary), test_fix),
                Err(stop) => (Err(stop), test_fix),
            },
        };
        ran += 1;
        match outcome {
            Ok(summary) => summaries.push(summary),
            Err((summary, mut d, hint)) => {
                failed = true;
                summaries.push(summary);
                details.append(&mut d);
                fixes.push(match hint {
                    Some(h) => format!("{h}; then {fix}"),
                    None => fix,
                });
            }
        }
    }
    summaries.retain(|s| !s.is_empty());
    if !skipped.is_empty() {
        // Skipped projects are not passes: they are named, counted, and never make `test` pass alone.
        if ran == 0 && !failed {
            return Check { id, status: Status::Skip, summary: skipped.join("; "), details: vec![], fix: None };
        }
        summaries.push(left_to_their_tool(skipped.len()));
        details.append(&mut skipped);
    }
    let summary = summaries.join("; ");
    if failed {
        Check::fail(id, summary, details, if fixes.is_empty() { "fix the Cargo workspace scope".to_string() } else { fixes.join(" && ") })
    } else if !details.is_empty() {
        Check { id, status: Status::Pass, summary, details, fix: None }
    } else {
        Check::pass(id, summary)
    }
}

/// `Ok(summary)` or `Err((summary, details, optional hint before the fix command))`.
type Outcome = Result<String, Stop>;
type Stop = (String, Vec<String>, Option<String>);

fn command(project: &Project, args: &[&str], extra: &[String], tail: &[&str]) -> Result<(bool, String, String), String> {
    let mut c: Command = cargo(&project.root);
    // The parsers below read the lines a quiet Cargo leaves out.
    c.env("CARGO_TERM_COLOR", "never").env("CARGO_TERM_QUIET", "false").args(args).args(extra).args(tail);
    let out = c.output().map_err(|e| format!("cannot run cargo {}: {e}", args.first().copied().unwrap_or("")))?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()))
}

fn fmt(root: &Path, project: &Project) -> Outcome {
    let (ok, stdout, stderr) = command(project, &["fmt", "--all", "--", "--check"], &[], &[]).map_err(|e| (e, vec![], None))?;
    if ok {
        return Ok(String::new());
    }
    let files: Vec<String> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("Diff in "))
        .map(|l| {
            let l = l.trim_end_matches(':');
            // `path:line` (rustfmt 1.9) or `path at line N` (older); paths may contain `C:`.
            let (path, line) = l.rsplit_once(':').filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit())).or_else(|| l.rsplit_once(" at line ")).unwrap_or((l, ""));
            let path = relativize(root, path).unwrap_or_else(|| path.to_string());
            if line.is_empty() {
                path
            } else {
                format!("{path}:{line}")
            }
        })
        .collect();
    if files.is_empty() {
        let err = first_line(&stderr);
        let hint = (err.contains("rustfmt") || err.contains("no such command")).then(|| "rustup component add rustfmt".to_string());
        return Err((format!("cargo fmt failed: {err}"), vec![], hint));
    }
    Err((format!("{} unformatted location(s)", files.len()), files, None))
}

fn clippy(project: &Project, extra: &[String], prefix: &str) -> Outcome {
    let (ok, _, stderr) =
        command(project, &["clippy", "--locked", "--workspace", "--all-targets", "--message-format=short"], extra, &["--", "-D", "warnings"]).map_err(|e| (e, vec![], None))?;
    if ok {
        return Ok(String::new());
    }
    // Short format: `path:line:col: level: message`. Summary lines carry no location.
    let diagnostics: Vec<String> = stderr
        .lines()
        .filter(|l| !l.starts_with("error") && !l.starts_with("warning") && (l.contains(": error") || l.contains(": warning")))
        .map(|l| {
            // Report paths with `/` like every other location; the message stays verbatim.
            let l = l.trim();
            let (location, message) = l.split_once(": ").unwrap_or((l, ""));
            format!("{prefix}{}: {message}", location.replace('\\', "/"))
        })
        .collect();
    if diagnostics.is_empty() {
        let err = first_line(&stderr);
        let hint = err.contains("lock file").then(|| lock_hint(project));
        return Err((format!("cargo clippy failed: {err}"), vec![], hint));
    }
    Err((format!("{} diagnostic(s)", diagnostics.len()), diagnostics, None))
}

/// The gate never writes `Cargo.lock`. In a rust-anything bridge crate its own build writes it.
fn lock_hint(project: &Project) -> String {
    if scan::is_rust_anything_bridge(&project.root) {
        format!("Cargo.lock is missing or outdated; `rust-anything build {}` writes it", project.root.display())
    } else {
        "Cargo.lock is missing or outdated; update it deliberately (`cargo update -w`)".to_string()
    }
}

/// What `cargo test` came to for one project.
enum Tested {
    Ran(String),
    /// An extension crate whose tests cannot link here: left to its tool, not a pass.
    Skipped(String),
}

/// One `cargo test` run.
enum Run {
    Counts(usize, usize, Vec<String>),
    Skipped(String),
}

fn test(root: &Path, project: &Project, extra: &[String], repeat: usize, use_nextest: bool) -> Result<Tested, Stop> {
    let runs = repeat.max(1);
    let mut failures: Vec<Vec<String>> = Vec::new();
    let (mut passed, mut failed) = (0, 0);
    for i in 0..runs {
        // A build failure (or zero tests) stops the repeats and is reported as a single run would.
        // An extension link failure shows on the first run and skips the project's remaining runs.
        let (p, f, names) = match test_run(root, project, extra, use_nextest)? {
            Run::Counts(p, f, names) => (p, f, names),
            Run::Skipped(reason) => return Ok(Tested::Skipped(reason)),
        };
        if i == 0 || f > 0 {
            (passed, failed) = (p, f);
        }
        failures.push(names);
    }
    let tag = if use_nextest { " (nextest; doctests not run)" } else { "" };
    if failures.iter().all(Vec::is_empty) {
        return Ok(Tested::Ran(if runs > 1 { format!("{passed} passed in each of {runs} runs{tag}") } else { format!("{passed} passed{tag}") }));
    }
    if runs == 1 {
        return Err((format!("{failed} failed, {passed} passed{tag}"), failures.remove(0), None));
    }
    let lines = repeated(&failures, runs);
    Err((format!("{} test(s) failed across {runs} runs{tag}", lines.len()), lines, None))
}

const EXTENSION_SKIP: &str = "extension module: cargo test cannot link it here; ";

/// A symbol the Python or Node host provides: `Py` then an uppercase letter or `_`, or `napi_`;
/// with `__imp_` (Windows) or one leading `_` (macOS) in front.
fn host_symbol(s: &str) -> bool {
    let s = s.strip_prefix("__imp_").unwrap_or(s);
    let s = s.strip_prefix('_').unwrap_or(s);
    // `PyInit_<module>` is the init function the extension itself defines; Python never provides
    // it, so it is never an unresolved host symbol (nor a masking reference to one).
    if s.starts_with("PyInit_") {
        return false;
    }
    s.strip_prefix("Py").and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_uppercase() || c == '_') || s.starts_with("napi_")
}

/// Whether stderr carries compiler errors besides the linker's own lines.
fn has_compiler_error(stderr: &str) -> bool {
    stderr.lines().map(str::trim_start).any(|l| {
        l.starts_with("error[")
            || l.strip_prefix("error:").is_some_and(|r| {
                let r = r.trim_start();
                !(r.starts_with("linking with")
                    || r.starts_with("could not compile")
                    || r.starts_with("test failed")
                    || r.starts_with("test run failed")
                    || r.starts_with("no tests to run")
                    || r.starts_with("process didn't exit"))
            })
    })
}

/// Linker output where every unresolved symbol is one the Python or Node host provides, and
/// nothing else went wrong: the extension module expects its host, so a test binary built
/// from it may not link. A compiler error, or one unresolved symbol of the crate's own or of
/// a C library, keeps the failure.
fn extension_link_failure(stderr: &str) -> bool {
    const MARKERS: [&str; 3] = ["undefined reference to", "undefined symbol:", "unresolved external symbol"];
    if has_compiler_error(stderr) {
        return false;
    }
    let quoted = |s: &str| s.trim_matches(['`', '\'', '"', ',', ' ']).to_string();
    let mut symbols: Vec<String> = Vec::new();
    let mut macos = false;
    for line in stderr.lines() {
        if let Some(rest) = MARKERS.iter().find_map(|m| line.split_once(m).map(|(_, r)| r)) {
            symbols.push(quoted(rest.split_whitespace().next().unwrap_or("")));
        } else if let Some(rest) = ["LNK2019", "LNK2001"].iter().find_map(|c| line.split_once(c).map(|(_, r)| r)) {
            // MSVC's message is localized; its codes are not. The symbol is the first token that
            // is not a plain lowercase word; with none, the line counts as an unknown symbol.
            let word = |t: &str| t.chars().all(|c| c.is_alphabetic() && !c.is_uppercase());
            let first = rest.trim_start_matches(':').split_whitespace().find(|t| t.is_ascii() && !word(t));
            symbols.push(first.map_or_else(String::new, quoted));
        } else if line.contains("Undefined symbols for architecture") {
            macos = true;
        } else if macos && line.trim_start().starts_with('"') {
            // `"_symbol", referenced from:` — the referencing lines that follow are not symbols.
            symbols.push(quoted(line.trim_start().split('"').nth(1).unwrap_or("")));
        }
    }
    !symbols.is_empty() && symbols.iter().all(|s| host_symbol(s))
}

/// The skip reason when an extension crate (`proof` names who verifies it) fails to link; any
/// other failure, and every failure in a crate that is not an extension module, is `None`.
fn classify_test_failure(stderr: &str, proof: Option<&str>) -> Option<String> {
    proof.filter(|_| extension_link_failure(stderr)).map(|p| format!("{EXTENSION_SKIP}{p}"))
}

/// An extension crate whose host link failure is left to its tool or host. A workspace root
/// that is itself an extension crate is not: `cargo test --workspace` there also runs its
/// members' tests, which a skip would leave unrun.
fn skips_as_extension(dir: &Path) -> bool {
    scan::extension_crate(dir) && !scan::declares_workspace_members(dir)
}

/// `cmd`, then `; <note>` when there is one.
fn with_note(cmd: &str, note: Option<&str>) -> String {
    note.map_or_else(|| cmd.to_string(), |n| format!("{cmd}; {n}"))
}

/// Who proves an extension crate: its tool's command (`fast_verify`: fast-anything's command and
/// its note), or its Python or Node host.
fn extension_proof(fast_verify: Option<(&str, Option<&str>)>, rust_anything: bool, manifest: &str) -> String {
    if let Some((cmd, note)) = fast_verify {
        with_note(&format!("{cmd} is the proof"), note)
    } else if rust_anything {
        let dir = manifest.strip_suffix("Cargo.toml").unwrap_or(manifest).trim_end_matches('/');
        format!("rust-anything gate {} is the proof", if dir.is_empty() { "." } else { dir })
    } else {
        "test it through its host (Python or Node)".to_string()
    }
}

fn left_to_their_tool(n: usize) -> String {
    format!("{n} extension crate(s) left to their tool")
}

/// Hint for a project whose tests all passed with zero tests run.
fn zero_tests_hint(rust_anything: bool, native_glue_verify: Option<(&str, Option<&str>)>) -> String {
    if let Some((cmd, note)) = native_glue_verify {
        with_note(&format!("add a unit test in src/port.rs for an edge case you reasoned about; `{cmd}` replays the recorded calls"), note)
    } else if rust_anything {
        "add Rust unit tests for the cases you reason about in src/port.rs (the recorded cases are checked by `rust-anything gate`)".to_string()
    } else {
        "add a test for the change, or `--skip test` if this package has none by design".to_string()
    }
}

/// One line per failing test name across `n` runs, sorted by name; the first panic text is kept.
fn repeated(runs: &[Vec<String>], n: usize) -> Vec<String> {
    const PANIC: &str = " — panicked at ";
    let mut by_name: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
    for entry in runs.iter().flatten() {
        let (name, panic) = entry.find(PANIC).map_or((entry.as_str(), ""), |i| entry.split_at(i));
        by_name.entry(name).or_insert((0, panic)).0 += 1;
    }
    by_name
        .into_iter()
        .map(|(name, (k, panic))| if k < n { format!("{name} — failed {k} of {n} runs (intermittent){panic}") } else { format!("{name} — failed {n} of {n} runs{panic}") })
        .collect()
}

fn strip_nextest_progress(name: &str) -> &str {
    // Nextest emits `(3/4) crate::bin test_name`; strip the run-order counter so
    // `--repeat` groups intermittent failures by test name across runs.
    if let Some(rest) = name.strip_prefix('(') {
        if let Some((counter, after)) = rest.split_once(") ") {
            if let Some((i, n)) = counter.split_once('/') {
                if !i.is_empty() && !n.is_empty() && i.bytes().all(|b| b.is_ascii_digit()) && n.bytes().all(|b| b.is_ascii_digit()) {
                    return after.trim();
                }
            }
        }
    }
    name
}

/// Parses `cargo nextest run` summary and FAIL lines from stderr/stdout.
fn parse_nextest_output(stdout: &str, stderr: &str) -> (usize, usize, Vec<String>) {
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for line in stderr.lines().chain(stdout.lines()) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Summary [") {
            if let Some((_, after)) = rest.split_once(':') {
                for part in after.split(',').map(str::trim) {
                    if let Some(n) = part.strip_suffix(" passed").and_then(|v| v.trim().parse::<usize>().ok()) {
                        passed = n;
                    } else if let Some(n) = part.strip_suffix(" failed").and_then(|v| v.trim().parse::<usize>().ok()) {
                        failed = n;
                    }
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("FAIL [") {
            if let Some((_, raw_name)) = rest.split_once("] ") {
                let name = strip_nextest_progress(raw_name.trim());
                if !name.is_empty() && seen.insert(name.to_string()) {
                    failures.push(name.to_string());
                }
            }
        }
    }
    (passed, failed, failures)
}

/// One `cargo test` or `cargo nextest run` run: `(passed, failed, failing tests)`, or the outcome that stops the gate.
fn test_run(root: &Path, project: &Project, extra: &[String], use_nextest: bool) -> Result<Run, Stop> {
    let args: &[&str] =
        if use_nextest { &["nextest", "run", "--locked", "--workspace", "--no-fail-fast", "--color=never"] } else { &["test", "--locked", "--workspace", "--no-fail-fast"] };
    let (ok, stdout, stderr) = command(project, args, extra, &[]).map_err(|e| (e, vec![], None))?;
    let (passed, failed, failures) = if use_nextest {
        parse_nextest_output(&stdout, &stderr)
    } else {
        let (p, f) = stdout.lines().filter_map(|l| l.strip_prefix("test result: ")).fold((0usize, 0usize), |(p, f), l| {
            let n = |key: &str| l.split(';').find_map(|part| part.trim().strip_suffix(key)?.trim().rsplit(' ').next()?.parse::<usize>().ok()).unwrap_or(0);
            (p + n(" passed"), f + n(" failed"))
        });
        let fails = if ok { vec![] } else { failed_tests(&stdout) };
        (p, f, fails)
    };
    let fast_verify = || scan::is_fast_anything_port(&project.root).then(|| tools::fast_port_command(root, &project.root, "verify"));
    let zero_tests_nextest = use_nextest
        && !ok
        && !has_compiler_error(&stderr)
        && passed == 0
        && failed == 0
        && failures.is_empty()
        && (stderr.contains("error: no tests to run") || stdout.contains("error: no tests to run"));
    if (ok && passed == 0) || zero_tests_nextest {
        let glue = fast_verify().filter(|_| project.root.join("src").join("port.rs").is_file());
        let hint = zero_tests_hint(scan::is_rust_anything_bridge(&project.root), glue.as_ref().map(|(c, n)| (c.as_str(), *n)));
        return Err(("0 tests ran".into(), vec![], Some(hint)));
    }
    if ok {
        return Ok(Run::Counts(passed, 0, vec![]));
    }
    if failures.is_empty() {
        let proof = skips_as_extension(&project.root).then(|| {
            let fast = fast_verify();
            extension_proof(fast.as_ref().map(|(c, n)| (c.as_str(), *n)), scan::is_rust_anything_bridge(&project.root), &project.manifest)
        });
        if let Some(reason) = classify_test_failure(&stderr, proof.as_deref()) {
            return Ok(Run::Skipped(reason));
        }
        // Build failure: show compiler errors with their locations.
        let mut errors = Vec::new();
        let mut lines = stderr.lines().peekable();
        while let Some(l) = lines.next() {
            if l.starts_with("error") && !l.starts_with("error: could not compile") && !l.starts_with("error: test failed") {
                let at = lines.peek().and_then(|n| n.trim().strip_prefix("--> ")).map(|a| format!(" ({a})")).unwrap_or_default();
                errors.push(format!("{l}{at}"));
            }
        }
        if errors.is_empty() {
            errors.push(first_line(&stderr));
        }
        return Err(("build or test harness failed".into(), errors, stderr.contains("lock file").then(|| lock_hint(project))));
    }
    Ok(Run::Counts(passed, failed, failures))
}

/// `name — panicked at file:line: message` for each failed test, from libtest output.
fn failed_tests(stdout: &str) -> Vec<String> {
    let mut panics: BTreeMap<String, String> = BTreeMap::new();
    let mut lines = stdout.lines();
    while let Some(l) = lines.next() {
        let Some(name) = l.strip_prefix("---- ").and_then(|r| r.strip_suffix(" stdout ----")) else { continue };
        let mut reason = String::new();
        while let Some(next) = lines.next() {
            if let Some((_, at)) = next.split_once("panicked at ") {
                let message = lines.next().unwrap_or("").trim();
                reason = format!(" — panicked at {} {message}", at.trim_end_matches(':').replace('\\', "/"));
                break;
            }
            if next.starts_with("---- ") || next.trim() == "failures:" {
                break;
            }
        }
        panics.insert(name.to_string(), reason);
    }
    stdout.lines().filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED")).map(|name| format!("{name}{}", panics.get(name).map_or("", String::as_str))).collect()
}

// ---------------------------------------------------------------- test counts

/// Test counts per file, and what the tests expect: values in their asserts, the names and
/// strings they mention, and `cases.jsonl` recordings.
fn count_tests(o: &Opts, c: &ScanConfig) -> Result<(BTreeMap<String, TestCounts>, integrity::Expectations), Vec<String>> {
    let inventory = crate::scope::discover(&c.root, &c.exclude, c.include_ignored).map_err(|e| vec![e])?;
    let manifests: Vec<_> = inventory.files.iter().filter(|p| p.file_name().is_some_and(|n| n == "Cargo.toml")).cloned().collect();
    let generated = scan::generated_bindings(&manifests);
    let mut files = BTreeMap::new();
    let mut expected = integrity::Expectations::default();
    let mut errors = Vec::new();
    for path in inventory.files.iter().filter(|p| p.extension().is_some_and(|x| x == "rs")) {
        let Ok(rel) = path.strip_prefix(&o.root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if crate::glob::any(&c.exclude, &rel) || generated.contains_key(path) {
            continue;
        }
        let read = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| Ok((scan::count_tests(&rel, &s)?, scan::test_terms(&rel, &s)?)));
        match read {
            Ok((n, terms)) => {
                expected.add_terms(&terms);
                if n != TestCounts::default() {
                    files.insert(rel, n);
                }
            }
            Err(e) => errors.push(format!("{rel}: {e}")),
        }
    }
    let recordings = crate::scope::discover_matching(&c.root, &[], c.include_ignored, &|p| p.file_name().is_some_and(|n| n == "cases.jsonl")).map_err(|e| vec![e])?;
    for path in &recordings.files {
        match std::fs::read_to_string(path) {
            Ok(text) => expected.add_cases(&text),
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    // fast-anything git-ignores `*.jsonl`, so its recordings are read by path, not from the inventory.
    for dir in manifests.iter().filter_map(|m| m.parent()).filter(|d| scan::is_fast_anything_port(d)) {
        let path = dir.join("recordings.jsonl");
        match std::fs::read_to_string(&path) {
            Ok(text) => expected.add_cases(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    if errors.is_empty() {
        Ok((files, expected))
    } else {
        Err(errors)
    }
}

fn total(files: &BTreeMap<String, TestCounts>) -> TestCounts {
    files.values().fold(TestCounts::default(), |a, n| TestCounts {
        tests: a.tests + n.tests,
        asserts: a.asserts + n.asserts,
        ignored: a.ignored + n.ignored,
        strong: a.strong + n.strong,
        weak: a.weak + n.weak,
    })
}

fn test_count_check(current: Option<&Result<BTreeMap<String, TestCounts>, Vec<String>>>, previous: Option<&Baseline>, path: &Path) -> Check {
    let current = match current {
        None => return Check::fail("test-count", "not verified (AST engine unavailable)", vec![], "build rust-guardrails with default features"),
        Some(Err(errors)) => return Check::fail("test-count", "test files could not be counted", errors.clone(), "fix the syntax error, or --exclude generated files"),
        Some(Ok(files)) => files,
    };
    let now = total(current);
    let shown = format!("{} tests, {} asserts, {} ignored", now.tests, now.asserts, now.ignored);
    let strength = format!("{} strong / {} weak", now.strong, now.weak);
    let Some(previous) = previous else {
        return Check::pass("test-count", format!("{shown}, {strength} (no baseline yet; recorded when the gate passes)"));
    };
    let before = total(&previous.files);
    // Strength is compared over the files whose baseline recorded it; older baselines skip it.
    let rated = total(&previous.files.iter().filter(|(f, _)| previous.rated.contains(*f)).map(|(f, n)| (f.clone(), *n)).collect());
    // Only a drop in strong asserts fails; more weak ones are reported (a new test may
    // legitimately end in `assert!(r.is_ok())`).
    let weaker = !previous.rated.is_empty() && now.strong < rated.strong;
    let more_weak = if previous.rated.is_empty() { 0 } else { now.weak.saturating_sub(rated.weak) };
    if !weaker && now.tests >= before.tests && now.asserts >= before.asserts && now.ignored <= before.ignored {
        let note = if more_weak > 0 { format!("; {more_weak} more weak assert(s) than at the last passing gate") } else { String::new() };
        return Check::pass("test-count", format!("{shown}, {strength} (baseline {}/{}/{}){note}", before.tests, before.asserts, before.ignored));
    }
    let mut details = Vec::new();
    for (file, old) in &previous.files {
        let new = current.get(file).copied().unwrap_or_default();
        let mut changes = Vec::new();
        let strong_dropped = previous.rated.contains(file) && new.strong < old.strong;
        for (name, o, n, worse) in [
            ("tests", old.tests, new.tests, new.tests < old.tests),
            ("asserts", old.asserts, new.asserts, new.asserts < old.asserts),
            ("ignored", old.ignored, new.ignored, new.ignored > old.ignored),
            ("strong asserts", old.strong, new.strong, strong_dropped),
            ("weak asserts", old.weak, new.weak, strong_dropped && new.weak > old.weak),
        ] {
            if worse {
                changes.push(format!("{name} {o} -> {n}"));
            }
        }
        if !changes.is_empty() {
            details.push(format!("{file}: {}", changes.join(", ")));
        }
    }
    for (file, new) in current {
        if !previous.files.contains_key(file) && new.ignored > 0 {
            details.push(format!("{file}: ignored 0 -> {}", new.ignored));
        }
    }
    // Strength on both sides, so a drop in strong asserts alone does not print equal numbers.
    let rated_before = if previous.rated.is_empty() { String::new() } else { format!(", {} strong / {} weak", rated.strong, rated.weak) };
    Check::fail(
        "test-count",
        format!("{shown}, {strength}; last passing gate had {} tests, {} asserts, {} ignored{rated_before}", before.tests, before.asserts, before.ignored),
        details,
        format!("restore the removed or weakened tests/asserts or the #[ignore]d test; if the reduction is intended, the user deletes {} and reruns gate", path.display()),
    )
}

// ---------------------------------------------------------------- known differences

/// Intended differences from a reference implementation, one JSON object per line:
/// `{"fn", "args", "actual", "reason"}`, the format rust-anything uses. The project's
/// differential test makes each listed case pass only with exactly `actual` and fail once it
/// matches the reference again; the gate checks that every entry is well formed and says why.
const KNOWN_DIFFS: &str = "known-diffs.jsonl";

/// `None` when no selected crate has the file. rust-anything bridge crates are left to
/// `rust-anything gate`, which checks the same file against its recording.
fn known_diffs_check(root: &Path, projects: &[Project]) -> Option<(Check, usize)> {
    let mut entries = 0;
    let mut problems = Vec::new();
    let mut found = false;
    for project in projects.iter().filter(|p| !scan::is_rust_anything_bridge(&p.root)) {
        let path = project.root.join(KNOWN_DIFFS);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        found = true;
        let shown = relativize(root, &path.to_string_lossy()).unwrap_or_else(|| path.display().to_string());
        let mut seen = std::collections::BTreeSet::new();
        for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let at = format!("{shown}:{}", i + 1);
            let Ok(v) = json::parse(line) else {
                problems.push(format!("{at}: not a JSON object"));
                continue;
            };
            let name = v.get("fn").and_then(Value::as_str).filter(|s| !s.is_empty());
            let args = v.get("args").filter(|a| matches!(a, Value::Arr(_)));
            let reason = v.get("reason").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
            match (name, args, v.get("actual"), reason) {
                (Some(name), Some(args), Some(_), Some(_)) => {
                    entries += 1;
                    if !seen.insert(format!("{name}{}", args.to_json())) {
                        problems.push(format!("{at}: `{name}` with these args is listed twice"));
                    }
                }
                (_, _, _, None) => problems.push(format!("{at}: needs a `reason`: why the code is meant to differ here")),
                _ => problems.push(format!("{at}: needs `fn` (string), `args` (array) and `actual`")),
            }
        }
    }
    if !found {
        return None;
    }
    let check = if problems.is_empty() {
        Check::pass("known-diffs", format!("{entries} intended difference(s), each with a reason"))
    } else {
        Check::fail(
            "known-diffs",
            format!("{} malformed entr{}", problems.len(), if problems.len() == 1 { "y" } else { "ies" }),
            problems,
            "one `{\"fn\", \"args\", \"actual\", \"reason\"}` object per line, copied from the failing differential case; only with the user's yes",
        )
    };
    Some((check, entries))
}

// ---------------------------------------------------------------- stall detection

/// Changes in a row that do not reduce the failing items before `gate` calls the work
/// stalled; the same rule as rust-anything's `trend.stalled`.
const STALL_AFTER: usize = 3;
/// Local run history, never committed (the directory gets its own `.gitignore` entry).
const HISTORY: &str = "gate-history.jsonl";

struct Trend {
    stalled: bool,
    best_before: usize,
}

/// The last gate run on exactly the current source, for `stop-hook`.
pub struct LastRun {
    pub verdict: String,
    pub stalled: bool,
    skipped: String,
}

impl LastRun {
    pub fn is_full_pass(&self) -> bool {
        self.verdict.starts_with("gate: PASS") && self.skipped.is_empty()
    }
}

fn history(root: &Path) -> Vec<Value> {
    std::fs::read_to_string(root.join(".rust-guardrails").join(HISTORY)).unwrap_or_default().lines().filter_map(|l| json::parse(l).ok()).collect()
}

/// `None` when no run is recorded at `root` or its sources changed since. The scope options
/// of that run are recorded with it, so the comparison covers the same files.
pub fn last_run(root: &Path) -> Option<LastRun> {
    let last = history(root).into_iter().find_map(|v| v.get("last").cloned())?;
    let exclude: Vec<String> = last.get("exclude")?.as_array().iter().filter_map(|v| v.as_str().map(String::from)).collect();
    let include_ignored = last.get("include_ignored").and_then(Value::as_bool) == Some(true);
    (source_hash(root, &exclude, include_ignored)? == last.str_of("sources")).then(|| LastRun {
        verdict: last.str_of("verdict").into(),
        stalled: last.get("stalled").and_then(Value::as_bool) == Some(true),
        skipped: last.str_of("skipped").into(),
    })
}

/// True the first time `stop-hook` asks about the current source under `root`. When that
/// cannot be recorded it is false: an unrecorded question would come back every turn.
pub fn ask_once(root: &Path) -> bool {
    let Some(sources) = source_hash(root, &[], false) else { return false };
    let mut lines = history(root);
    if lines.iter().any(|v| v.str_of("asked") == sources) {
        return false;
    }
    lines.retain(|v| v.get("asked").is_none());
    lines.push(obj([("asked", sources.into())]));
    write_history(root, &lines)
}

fn write_history(root: &Path, lines: &[Value]) -> bool {
    let dir = root.join(".rust-guardrails");
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        let _ = std::fs::write(&ignore, format!("# Local rust-guardrails gate history; the baseline next to it is committed.\n{HISTORY}\n"));
    }
    std::fs::write(dir.join(HISTORY), lines.iter().map(|v| v.to_json() + "\n").collect::<String>()).is_ok()
}

/// Records this run and, for a failing one, returns the trend. Rerunning the gate on
/// unchanged code is not another attempt, runs with a different set of executed checks are
/// not compared, and a passing gate clears the attempts.
fn track(o: &Opts, c: &ScanConfig, sources: Option<String>, checks: &str, failing: usize, verdict: &str, skipped: &str) -> Option<Trend> {
    let old = history(&o.root);
    let Some(sources) = sources else {
        if failing == 0 {
            let _ = std::fs::remove_file(o.root.join(".rust-guardrails").join(HISTORY));
        }
        return None;
    };
    let (runs, trend) = if failing == 0 { (vec![], None) } else { attempts(&old, checks, &sources, failing) };
    let last = obj([
        ("verdict", verdict.into()),
        ("skipped", skipped.into()),
        ("stalled", trend.as_ref().is_some_and(|t| t.stalled).into()),
        ("sources", sources.into()),
        ("exclude", Value::Arr(c.exclude.iter().map(|e| e.as_str().into()).collect())),
        ("include_ignored", c.include_ignored.into()),
    ]);
    let mut lines: Vec<Value> = runs.iter().map(|(s, f)| obj([("checks", checks.into()), ("sources", s.as_str().into()), ("failing", (*f).into())])).collect();
    lines.push(obj([("last", last)]));
    lines.extend(old.into_iter().filter(|v| v.get("asked").is_some()));
    // History is a convenience: failing to write it must not change the gate's verdict.
    write_history(&o.root, &lines);
    trend
}

fn attempts(old: &[Value], checks: &str, sources: &str, failing: usize) -> (Vec<(String, usize)>, Option<Trend>) {
    let mut runs: Vec<(String, usize)> =
        old.iter().filter(|v| v.str_of("checks") == checks).filter_map(|v| Some((v.str_of("sources").to_string(), v.get("failing")?.as_f64()? as usize))).collect();
    match runs.last_mut() {
        Some(last) if last.0 == sources => last.1 = failing,
        _ => runs.push((sources.to_string(), failing)),
    }
    let keep = runs.len().saturating_sub(10);
    runs.drain(..keep);
    let trend = stall_trend(&runs.iter().map(|r| r.1).collect::<Vec<_>>());
    (runs, Some(trend))
}

fn stall_trend(failing: &[usize]) -> Trend {
    let n = failing.len();
    let best_before = failing[..n.saturating_sub(STALL_AFTER)].iter().copied().min().unwrap_or(usize::MAX);
    let stalled = n > STALL_AFTER && failing[n - STALL_AFTER..].iter().all(|f| *f >= best_before);
    Trend { stalled, best_before }
}

/// FNV-1a over the selected sources and manifests, paths included, so any edit, rename or
/// new file is a new attempt.
fn source_hash(root: &Path, exclude: &[String], include_ignored: bool) -> Option<String> {
    let inventory = crate::scope::discover(root, exclude, include_ignored).ok()?;
    let mut files: Vec<&std::path::PathBuf> = inventory.files.iter().collect();
    files.sort();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for path in files {
        let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        if crate::glob::any(exclude, &rel) {
            continue;
        }
        feed(rel.as_bytes());
        feed(&std::fs::read(path).unwrap_or_default());
    }
    Some(format!("{hash:016x}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Baseline {
    files: BTreeMap<String, TestCounts>,
    /// Files whose entry recorded `strong`/`weak`; for the others those counts are unknown
    /// (older baselines) and not compared.
    rated: BTreeSet<String>,
    /// Entries in the selected `known-diffs.jsonl` files; `None` in older baselines.
    known_diffs: Option<usize>,
    /// Hashes of the protected fixtures and snapshots; `None` in older baselines.
    fixtures: Option<BTreeMap<String, String>>,
    /// Error paths no test named at the last passing gate; `None` in older baselines, where
    /// every current one is accepted once.
    untested_errors: Option<UntestedErrors>,
}

impl Baseline {
    fn read(path: &Path) -> Result<Option<Self>, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => Self::parse(&s).map(Some).map_err(|e| format!("gate baseline {}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("gate baseline {}: {e}", path.display())),
        }
    }

    /// The version committed at `HEAD`, when the baseline is inside a Git work tree.
    fn read_head(path: &Path) -> Option<Self> {
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let name = path.file_name()?.to_string_lossy();
        let out = Command::new("git").arg("-C").arg(dir).args(["show", &format!("HEAD:./{name}")]).output().ok()?;
        out.status.success().then(|| Self::parse(&String::from_utf8_lossy(&out.stdout)).ok()).flatten()
    }

    /// The stricter of the working and committed baselines: the larger test and assert
    /// counts, the smaller `#[ignore]` counts, the committed fixture hashes and untested set.
    fn merge(working: Option<Self>, head: Option<Self>) -> Option<Self> {
        let (mut w, h) = match (working, head) {
            (w, None) => return w,
            (None, h) => return h,
            (Some(w), Some(h)) => (w, h),
        };
        for (file, hc) in h.files {
            let head_rated = h.rated.contains(&file);
            let both_rated = head_rated && w.rated.contains(&file);
            let present = w.files.contains_key(&file);
            let e = w.files.entry(file.clone()).or_insert(hc);
            e.tests = e.tests.max(hc.tests);
            e.asserts = e.asserts.max(hc.asserts);
            e.ignored = e.ignored.min(hc.ignored);
            if both_rated {
                e.strong = e.strong.max(hc.strong);
                e.weak = e.weak.min(hc.weak);
            } else if head_rated && (!present || !w.rated.contains(&file)) {
                e.strong = hc.strong;
                e.weak = hc.weak;
                w.rated.insert(file);
            }
        }
        if let Some(hf) = h.fixtures {
            w.fixtures.get_or_insert_with(BTreeMap::new).extend(hf);
        }
        if let Some(he) = h.untested_errors {
            // A committed baseline that predates combinator detection says nothing about them;
            // the working copy then decides, so they are accepted once and not until a commit.
            let combinators = he.combinators.or(w.untested_errors.and_then(|we| we.combinators));
            w.untested_errors = Some(UntestedErrors { direct: he.direct, combinators });
        }
        w.known_diffs = w.known_diffs.or(h.known_diffs);
        Some(w)
    }

    fn parse(source: &str) -> Result<Self, String> {
        let v = json::parse(source)?;
        if v.str_of("tool") != "rust-guardrails-gate" || v.get("schema_version").and_then(Value::as_f64) != Some(1.0) {
            return Err("expected rust-guardrails-gate schema_version 1".into());
        }
        let Some(Value::Obj(entries)) = v.get("files") else { return Err("files must be an object".into()) };
        let count = |v: &Value| v.as_f64().filter(|n| *n >= 0.0 && n.fract() == 0.0).map(|n| n as usize);
        let mut files = BTreeMap::new();
        let mut rated = BTreeSet::new();
        for (file, counts) in entries {
            let n = |key: &str| counts.get(key).and_then(count).ok_or(format!("{file}: invalid {key}"));
            let mut entry = TestCounts { tests: n("tests")?, asserts: n("asserts")?, ignored: n("ignored")?, strong: 0, weak: 0 };
            if counts.get("strong").is_some() || counts.get("weak").is_some() {
                entry.strong = n("strong")?;
                entry.weak = n("weak")?;
                rated.insert(file.clone());
            }
            files.insert(file.clone(), entry);
        }
        let fixtures = match v.get("fixtures") {
            Some(Value::Obj(f)) => {
                Some(f.iter().map(|(k, h)| h.as_str().map(|h| (k.clone(), h.to_string())).ok_or(format!("fixtures.{k}: expected a hash"))).collect::<Result<_, String>>()?)
            }
            _ => None,
        };
        let detection = match v.get("error_detection") {
            None => 1,
            Some(n) => count(n).ok_or("error_detection: expected a whole number")?,
        };
        let untested_errors = match v.get("untested_errors") {
            Some(Value::Arr(items)) => {
                let untested = items.iter().map(|i| i.as_str().map(String::from).ok_or("untested_errors: expected strings".to_string())).collect::<Result<_, String>>()?;
                Some(UntestedErrors::new(untested, detection))
            }
            _ => None,
        };
        Ok(Baseline { files, rated, known_diffs: v.get("known_diffs").and_then(count), fixtures, untested_errors })
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let t = total(&self.files);
        let counts = |n: &TestCounts, rated: bool| {
            let mut fields = vec![("tests", n.tests.into()), ("asserts", n.asserts.into()), ("ignored", n.ignored.into())];
            if rated {
                fields.extend([("strong", n.strong.into()), ("weak", n.weak.into())]);
            }
            obj(fields)
        };
        let doc = obj([
            ("tool", "rust-guardrails-gate".into()),
            ("schema_version", 1usize.into()),
            (
                "note",
                "Written by `rust-guardrails gate` after a passing run. The committed version counts: to accept fewer tests or changed fixtures, commit a changed or deleted file."
                    .into(),
            ),
            ("totals", counts(&t, !self.rated.is_empty())),
            ("files", obj(self.files.iter().map(|(f, n)| (f.as_str(), counts(n, self.rated.contains(f)))))),
            ("known_diffs", self.known_diffs.map_or(Value::Null, Value::from)),
            ("fixtures", self.fixtures.as_ref().map_or(Value::Null, |f| obj(f.iter().map(|(k, h)| (k.as_str(), h.as_str().into()))))),
            ("error_detection", integrity::ERROR_DETECTION.into()),
            ("untested_errors", self.untested_errors.as_ref().map_or(Value::Null, |u| Value::Arr(u.direct.iter().map(|s| s.as_str().into()).collect()))),
        ]);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        }
        std::fs::write(path, doc.to_json() + "\n").map_err(|e| format!("write gate baseline {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_reports_intermittent_and_constant_failures() {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let runs = [v(&["a"]), v(&[]), v(&["a", "b"])];
        assert_eq!(repeated(&runs, 3), ["a — failed 2 of 3 runs (intermittent)", "b — failed 1 of 3 runs (intermittent)"]);
        assert_eq!(repeated(&[v(&["c"]), v(&["c"])], 2), ["c — failed 2 of 2 runs"]);
        let runs = [v(&["a — panicked at x.rs:1:1 boom"]), v(&[])];
        assert_eq!(repeated(&runs, 2), ["a — failed 1 of 2 runs (intermittent) — panicked at x.rs:1:1 boom"]);
    }

    const LINUX: &str = "  = note: /usr/bin/ld: x.o: in function `a': undefined reference to `PyLong_FromLong'\n";
    const WINDOWS: &str = "error LNK2019: unresolved external symbol __imp_PyUnicode_FromStringAndSize referenced in function f\n";
    const MACOS: &str = "  = note: Undefined symbols for architecture arm64:\n            \"_PyErr_SetString\", referenced from:\n";
    const NAPI: &str = "rust-lld: error: undefined symbol: napi_create_string_utf8\n";

    #[test]
    fn extension_link_failures_are_recognised() {
        let localized = "e.o : error LNK2019: símbolo externo PyLong_FromLong sin resolver al que se hace referencia en la función t\n";
        for sample in [LINUX, WINDOWS, MACOS, NAPI, localized] {
            assert!(extension_link_failure(sample), "{sample}");
        }
        assert!(!extension_link_failure("error[E0425]: cannot find value `x` in this scope\n"));
        assert!(!extension_link_failure("test tests::a ... FAILED\n"));
        // A link error about the crate's own symbol is a real failure.
        assert!(!extension_link_failure("undefined reference to `my_helper'\n"));
        assert!(!extension_link_failure("e.o : error LNK2019: unresolved external symbol my_helper referenced in function t\n"));
        assert!(!extension_link_failure("Undefined symbols for architecture arm64:\n  \"_my_helper\", referenced from:\n"));
    }

    #[test]
    fn a_link_failure_is_a_skip_only_when_every_symbol_is_a_host_symbol() {
        // A compiler error next to a host link error (another test target) stays a failure.
        assert!(!extension_link_failure(&format!("error[E0425]: cannot find value `x` in this scope\n{LINUX}error: could not compile `demo`\n")));
        assert!(!extension_link_failure(&format!("error: cannot find macro `m` in this scope\n{LINUX}")));
        assert!(extension_link_failure(&format!("{LINUX}error: linking with `cc` failed: exit status: 1\nerror: could not compile `demo` (lib test)\n")));
        // A host-named function that references a missing user symbol does not make it a host symbol.
        assert!(!extension_link_failure("e.o : error LNK2019: unresolved external symbol my_helper referenced in function PyInit_demo\n"));
        assert!(!extension_link_failure("e.o : error LNK2019: símbolo externo my_helper sin resolver al que se hace referencia en la función PyInit_demo\n"));
        assert!(!extension_link_failure("Undefined symbols for architecture arm64:\n  \"_my_helper\", referenced from:\n      _PyInit_demo in demo.o\n"));
        assert!(!extension_link_failure("/usr/bin/ld: x.o: in function `PyInit_demo': undefined reference to `my_helper'\n"));
        // Localized MSVC: a lowercase user symbol must not be skipped as prose.
        assert!(!extension_link_failure("e.o : error LNK2019: símbolo externo helper sin resolver al que se hace referencia en la función PyInit_demo\n"));
        assert!(extension_link_failure("e.o : error LNK2019: símbolo externo PyLong_FromLong sin resolver al que se hace referencia en la función PyInit_demo\n"));
        assert!(!extension_link_failure("undefined reference to `PyInit_demo'\n"));
        // One host symbol and one of the crate's own, both unresolved.
        assert!(!extension_link_failure(&format!("{LINUX}undefined reference to `my_helper'\n")));
        assert!(!extension_link_failure("Undefined symbols for architecture arm64:\n  \"_PyErr_SetString\", referenced from:\n  \"_my_helper\", referenced from:\n"));
        // Several host symbols are fine.
        assert!(extension_link_failure(&format!("{LINUX}{NAPI}")));
        // `Py` alone does not make a host symbol.
        for s in ["PyramidArea", "Python_init", "Pyx_helper", "_PyramidArea", "PyInit_demo", "__imp_PyInit_demo", "_PyInit_demo", "pyfoo", "napi", "Py"] {
            assert!(!host_symbol(s), "{s}");
        }
        for s in ["PyLong_FromLong", "__imp_PyUnicode_FromStringAndSize", "_PyErr_SetString", "napi_create_string_utf8", "Py_DecRef"] {
            assert!(host_symbol(s), "{s}");
        }
        assert!(!extension_link_failure("undefined reference to `PyramidArea'\n"));
    }

    #[test]
    fn only_extension_crates_are_skipped_for_a_link_failure() {
        let tool = Some("fast-anything verify demo is the proof");
        assert_eq!(classify_test_failure(LINUX, tool).as_deref(), Some("extension module: cargo test cannot link it here; fast-anything verify demo is the proof"));
        assert_eq!(classify_test_failure(LINUX, None), None, "a normal crate with a link error is a failure");
        assert_eq!(classify_test_failure("error[E0425]: cannot find value\n", tool), None, "other build failures stay failures");
    }

    #[test]
    fn extension_crates_of_no_tool_point_to_their_host() {
        assert_eq!(extension_proof(None, false, "Cargo.toml"), "test it through its host (Python or Node)");
        assert_eq!(extension_proof(Some(("fast-anything verify demo", None)), false, "Cargo.toml"), "fast-anything verify demo is the proof");
        assert_eq!(extension_proof(Some(("fast-anything verify demo", Some("why"))), false, "Cargo.toml"), "fast-anything verify demo is the proof; why");
        assert_eq!(extension_proof(None, true, "crates/br/Cargo.toml"), "rust-anything gate crates/br is the proof");
        assert_eq!(extension_proof(None, true, "Cargo.toml"), "rust-anything gate . is the proof");
    }

    #[test]
    fn zero_tests_in_native_glue_ports_point_to_port_rs() {
        let hint = zero_tests_hint(false, Some(("fast-anything verify demo", None)));
        assert_eq!(hint, "add a unit test in src/port.rs for an edge case you reasoned about; `fast-anything verify demo` replays the recorded calls");
        assert!(zero_tests_hint(true, None).contains("rust-anything gate"));
        assert!(zero_tests_hint(false, None).contains("--skip test"));
    }

    #[test]
    fn skipped_extension_crates_are_counted_not_passed() {
        assert_eq!(left_to_their_tool(1), "1 extension crate(s) left to their tool");
        assert_eq!(left_to_their_tool(3), "3 extension crate(s) left to their tool");
    }

    #[test]
    fn failed_tests_carry_their_panic_location() {
        let out = "running 2 tests\ntest a::ok ... ok\ntest a::bad ... FAILED\n\nfailures:\n\n---- a::bad stdout ----\n\nthread 'a::bad' panicked at src/lib.rs:7:9:\nassertion `left == right` failed\n  left: 1\n right: 2\n\nfailures:\n    a::bad\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored\n";
        assert_eq!(failed_tests(out), ["a::bad — panicked at src/lib.rs:7:9 assertion `left == right` failed"]);
    }

    #[test]
    fn fewer_asserts_fail_and_name_the_file() {
        let mut before = BTreeMap::new();
        before.insert("tests/it.rs".to_string(), TestCounts { tests: 2, asserts: 4, ignored: 0, strong: 0, weak: 0 });
        let mut now = BTreeMap::new();
        now.insert("tests/it.rs".to_string(), TestCounts { tests: 2, asserts: 3, ignored: 1, strong: 0, weak: 0 });
        let c = test_count_check(
            Some(&Ok(now)),
            Some(&Baseline { files: before, rated: BTreeSet::new(), known_diffs: None, fixtures: None, untested_errors: None }),
            Path::new("b.json"),
        );
        assert_eq!(c.status, Status::Fail);
        assert_eq!(c.details, ["tests/it.rs: asserts 4 -> 3, ignored 0 -> 1"]);
    }

    fn counts_with(strong: usize, weak: usize) -> BTreeMap<String, TestCounts> {
        BTreeMap::from([("tests/it.rs".to_string(), TestCounts { tests: 2, asserts: 3, ignored: 0, strong, weak })])
    }

    #[test]
    fn weakened_assertions_fail() {
        let before = Baseline { files: counts_with(2, 0), rated: BTreeSet::from(["tests/it.rs".to_string()]), known_diffs: None, fixtures: None, untested_errors: None };
        let c = test_count_check(Some(&Ok(counts_with(1, 1))), Some(&before), Path::new("b.json"));
        assert_eq!(c.status, Status::Fail);
        assert_eq!(c.details, ["tests/it.rs: strong asserts 2 -> 1, weak asserts 0 -> 1"]);
        // Tests and asserts are unchanged; the summary shows what dropped.
        assert_eq!(c.summary, "2 tests, 3 asserts, 0 ignored, 1 strong / 1 weak; last passing gate had 2 tests, 3 asserts, 0 ignored, 2 strong / 0 weak");
        assert_eq!(test_count_check(Some(&Ok(counts_with(3, 0))), Some(&before), Path::new("b.json")).status, Status::Pass);
    }

    #[test]
    fn a_workspace_root_that_is_an_extension_crate_keeps_its_failure() {
        let dir = std::env::temp_dir().join(format!("rust-guardrails-ext-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let package = "[package]\nname = \"ext\"\nversion = \"0.1.0\"\n\n[dependencies]\npyo3 = { version = \"0.22\", features = [\"extension-module\"] }\n";
        std::fs::write(dir.join("Cargo.toml"), package).unwrap();
        assert!(skips_as_extension(&dir), "a lone extension crate is left to its host");
        // fast-anything writes an empty `[workspace]` so the port is a crate of its own.
        std::fs::write(dir.join("Cargo.toml"), format!("{package}\n[workspace]\n")).unwrap();
        assert!(skips_as_extension(&dir));
        std::fs::write(dir.join("Cargo.toml"), format!("{package}\n[workspace]\nmembers = [\"core\"]\n")).unwrap();
        assert!(!skips_as_extension(&dir), "the members' tests would go unrun");
        std::fs::write(dir.join("Cargo.toml"), format!("[workspace]\nresolver = \"2\"\nmembers = [\n    \"core\",\n]\n\n{package}")).unwrap();
        assert!(!skips_as_extension(&dir));
        std::fs::write(dir.join("Cargo.toml"), format!("{package}\n[workspace] # the root\nmembers = [\"core\"]\n")).unwrap();
        assert!(!skips_as_extension(&dir), "a comment after the header still opens the table");
        std::fs::write(dir.join("Cargo.toml"), format!("{package}\n[workspace]\nmembers = []  # none yet\n")).unwrap();
        assert!(skips_as_extension(&dir));
        // Cargo makes path dependencies members implicitly, with or without a `members` key.
        let with_path = package.replace("[dependencies]\n", "[dependencies]\ncore = { path = \"core\" }\n");
        std::fs::write(dir.join("Cargo.toml"), format!("{with_path}\n[workspace]\n")).unwrap();
        assert!(!skips_as_extension(&dir), "the implicit member's tests would go unrun");
        std::fs::write(dir.join("Cargo.toml"), format!("{package}\n[dev-dependencies.core]\npath = \"core\"\n\n[workspace]\nmembers = []\n")).unwrap();
        assert!(!skips_as_extension(&dir));
        std::fs::write(dir.join("Cargo.toml"), &with_path).unwrap();
        assert!(skips_as_extension(&dir), "without `[workspace]` the crate is not a root: its tests are all `cargo test` runs");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn adding_weak_assertions_passes() {
        let before = Baseline { files: counts_with(2, 0), rated: BTreeSet::from(["tests/it.rs".to_string()]), known_diffs: None, fixtures: None, untested_errors: None };
        let c = test_count_check(Some(&Ok(counts_with(2, 1))), Some(&before), Path::new("b.json"));
        assert_eq!(c.status, Status::Pass);
        assert!(c.summary.contains("1 more weak assert(s)"), "{}", c.summary);
    }

    #[test]
    fn old_baselines_without_strength_pass() {
        let json = r#"{"tool":"rust-guardrails-gate","schema_version":1,"files":{"tests/it.rs":{"tests":2,"asserts":3,"ignored":0}}}"#;
        let before = Baseline::parse(json).unwrap();
        assert!(before.rated.is_empty());
        assert_eq!(test_count_check(Some(&Ok(counts_with(0, 3))), Some(&before), Path::new("b.json")).status, Status::Pass);
    }

    #[test]
    fn merge_keeps_the_larger_strong_and_the_smaller_weak() {
        let rated = |strong, weak| Baseline {
            files: counts_with(strong, weak),
            rated: BTreeSet::from(["tests/it.rs".to_string()]),
            known_diffs: None,
            fixtures: None,
            untested_errors: None,
        };
        let unrated = Baseline { files: counts_with(0, 0), rated: BTreeSet::new(), known_diffs: None, fixtures: None, untested_errors: None };
        let merged = Baseline::merge(Some(rated(1, 2)), Some(rated(2, 3))).unwrap();
        assert_eq!(merged.files["tests/it.rs"].strong, 2);
        assert_eq!(merged.files["tests/it.rs"].weak, 2);
        let merged = Baseline::merge(Some(unrated.clone()), Some(rated(2, 0))).unwrap();
        assert!(merged.rated.contains("tests/it.rs") && merged.files["tests/it.rs"].strong == 2);
        assert!(Baseline::merge(Some(rated(2, 0)), Some(unrated)).unwrap().rated.contains("tests/it.rs"));
    }

    #[test]
    fn three_changes_without_fewer_failures_are_a_stall() {
        assert!(!stall_trend(&[5, 6, 6]).stalled, "too few attempts");
        assert!(!stall_trend(&[5, 6, 6, 4]).stalled, "the last change made progress");
        assert!(stall_trend(&[5, 6, 5, 7]).stalled);
        assert_eq!(stall_trend(&[9, 5, 6, 5, 7]).best_before, 5);
        assert!(!stall_trend(&[9, 8, 7, 6, 5]).stalled);
    }

    #[test]
    fn moving_tests_between_files_keeps_the_totals() {
        let mut before = BTreeMap::new();
        before.insert("a.rs".to_string(), TestCounts { tests: 2, asserts: 2, ignored: 0, strong: 0, weak: 0 });
        let mut now = BTreeMap::new();
        now.insert("b.rs".to_string(), TestCounts { tests: 2, asserts: 2, ignored: 0, strong: 0, weak: 0 });
        assert_eq!(
            test_count_check(
                Some(&Ok(now)),
                Some(&Baseline { files: before, rated: BTreeSet::new(), known_diffs: None, fixtures: None, untested_errors: None }),
                Path::new("b.json")
            )
            .status,
            Status::Pass
        );
    }

    #[test]
    fn parse_nextest_output_handles_pass_fail_and_zero() {
        let pass_err = "     Summary [   0.042s] 12 tests run: 12 passed, 1 skipped\n";
        assert_eq!(parse_nextest_output("", pass_err), (12, 0, vec![]));

        // Exact shape emitted by cargo-nextest 0.9.154: progress counters + duplicate summary FAIL lines.
        let fail_err = "\
        PASS [   0.012s] (1/4) pf::it ok_it
        FAIL [   0.011s] (3/4) pf::it bad_it
        FAIL [   0.012s] (4/4) pf tests::bad_unit
     Summary [   0.015s] 4 tests run: 2 passed, 2 failed, 0 skipped
        FAIL [   0.011s] (3/4) pf::it bad_it
        FAIL [   0.012s] (4/4) pf tests::bad_unit
error: test run failed
";
        let (p, f, fails) = parse_nextest_output("", fail_err);
        assert_eq!((p, f), (2, 2));
        assert_eq!(fails, vec!["pf::it bad_it", "pf tests::bad_unit"]);

        let zero_err = "     Summary [   0.000s] 0 tests run: 0 passed, 0 skipped\nerror: no tests to run\n";
        assert_eq!(parse_nextest_output("", zero_err), (0, 0, vec![]));
        assert!(!has_compiler_error(zero_err));

        let (p, f, fails) = parse_nextest_output("", "error[E0425]: cannot find value\n");
        assert_eq!((p, f), (0, 0));
        assert!(fails.is_empty());

        // Legacy/no-counter FAIL lines keep their full name.
        let legacy = "        FAIL [   0.012s] app::unit tests::bad_math\n     Summary [   0.020s] 1 test run: 0 passed, 1 failed\n";
        assert_eq!(parse_nextest_output("", legacy), (0, 1, vec!["app::unit tests::bad_math".to_string()]));
    }

    #[test]
    fn gate_pr_markdown_renders_table_action_and_notes() {
        let checks = vec![Check::pass("fmt", ""), Check::fail("test", "1 failed, 2 passed", vec!["a::bad".into()], "cargo test --workspace")];
        let notes = vec!["rules: follow rust/RULES.md".into()];
        let out = to_pr_markdown(&checks, "gate: FAIL (test)", &notes, 5);
        assert!(out.contains("### rust-guardrails gate — FAIL"));
        assert!(out.contains("| `fmt` | pass |"));
        assert!(out.contains("| `test` | FAIL | 1 failed, 2 passed |"));
        assert!(out.contains("#### Action required"));
        assert!(out.contains("fix: `cargo test --workspace`"));
        assert!(out.contains("#### Notes"));
        assert!(out.contains("`gate: FAIL (test)`"));
    }
}
