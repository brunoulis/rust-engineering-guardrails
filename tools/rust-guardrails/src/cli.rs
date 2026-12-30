//! Argument parsing (no clap: keeps the core dependency-free).

use std::path::PathBuf;

use crate::model::{Profile, Severity};
use crate::scan::EngineChoice;

pub const USAGE: &str = "\
rust-guardrails — read-only Rust auditor

USAGE:
  rust-guardrails report        [ROOT] [OPTIONS]   unified audit + prioritized refactoring plan
  rust-guardrails trace         [ROOT] [OPTIONS]   trace HTTP/handler call hops and flag PINBALL_INDIRECTION
  rust-guardrails watch         [ROOT] [OPTIONS]   incremental edit-audit loop (deltas only after cycle 1)
  rust-guardrails gate          [ROOT] [OPTIONS]   done-check: fmt, clippy, tests and anti-shortcut rules
  rust-guardrails audit         [ROOT] [OPTIONS]   legacy candidate list (schema 1)
  rust-guardrails triage        [ROOT] [OPTIONS]   legacy per-file inspection queue
  rust-guardrails bench-compare [OPTIONS]          compare criterion/hyperfine results
  rust-guardrails topology      [ROOT]             raw `cargo metadata --no-deps` JSON
  rust-guardrails explain       [RULE]             playbook for a rule (no RULE: list rules)
  rust-guardrails rules         [ROOT] [--add TEXT]  project rules (rust/RULES.md, shared with rust-anything)
  rust-guardrails doctor        [ROOT] [--format F]  check toolchain, Git, config and baseline readiness
  rust-guardrails init          [ROOT] [--force|--dry-run]  generate .rust-rails.toml tailored to the project
  rust-guardrails stop-hook     [--settings]       Claude Code Stop hook: ask for `gate` when Rust changed since its last pass

SOURCE OPTIONS (report, gate, audit, triage):
  --profile service|engine|library|ffi|prototype   (default service)
  --hot GLOB            mark matching files as known hot paths (repeatable)
  --exclude GLOB        skip matching files (repeatable)
  --include-tests       also scan test files and #[cfg(test)] items/statements
  --include-ignored     include Git-ignored source files and Cargo manifests
  --changed             scan only .rs files changed against HEAD (plus untracked files)
  --changed-base REF    scan only .rs files changed against Git revision REF
  --engine auto|ast|heuristic   (default auto: ast when compiled in)
  --max-file-lines N (1000)  --max-fn-lines N (80)  --max-fields N (15)  --max-methods N (30)  --max-hops N (2, trace)
  --limit N             findings shown per section (default 30)
  --format FMT          report: text|agent|markdown|json|sarif|guardrails|pr; trace: text|agent|json; gate: text|json|pr; watch: agent|text; rules/doctor/init/audit/triage/bench-compare: text|json
  --verbose             report --format agent: also info findings, evidence and limitations
  --jobs N              cap Cargo build jobs and test threads for report/gate
  --low-memory          set CARGO_INCREMENTAL=0 and default --jobs to 1 for report/gate
  --config FILE         project profile (default ROOT/.rust-rails.toml)
  --write-baseline FILE write a debt snapshot (report only)
  --baseline FILE       compare debt in report without --criterion
  --debt-baseline FILE  compare debt, including alongside Criterion
  --audit-json FILE     import a saved cargo-audit JSON report
  --output FILE         write the report to FILE instead of stdout

ANALYZERS (report). Source scan and cargo metadata (--frozen, read-only) run by default:
  --with LIST           add analyzers: clippy,llvm-lines (comma-separated) or `all`
  --deep                same as --with all
  --no-metadata         skip cargo metadata
  --clippy-arg ARG      extra argument for cargo clippy before `--` (repeatable, e.g. --features=x)
  --llvm-lines-package P    package for cargo llvm-lines in a workspace
  --llvm-lines-file F   parse saved `cargo llvm-lines` output instead of running it
  --llvm-top N          top functions reported (default 10)
  --plan-limit N        refactoring plan items (default 20)
  --fail-on SEVERITY    exit 1 for non-exempt findings at info|medium|high|blocker
                       with a debt baseline, only new/escalated findings gate
                       failed requested analyzers always fail a configured gate

BENCHMARKS (report, bench-compare):
  --criterion DIR --baseline NAME [--candidate NAME (default new)]
  --hyperfine BASE.json CAND.json
  --noise PCT           changes below this are inconclusive (default 2)
  --max-regression PCT  a regression above this is a blocker (exit 1 in bench-compare)

GATE (exit 0 only when every check passes; one line per check, a fix: line per failure):
  checks: fmt, clippy (-D warnings), test, test-count (tests, asserts and strong asserts
          not below the last passing gate, #[ignore] not above it; strong: assert_eq!/assert_ne!
          not against a bool and specific matches!; more weak asserts are only reported, other
          assert! forms are not rated), unfinished (todo!/unimplemented!),
          panic-in-result-fn (unwrap/expect/panic! in a fn returning Result, unless the line
          or the comment above carries `// INFALLIBLE: <why>`; `.join().unwrap()` is exempt), unsafe-docs (`// SAFETY:`),
          fixtures (snapshots/fixtures/cases.jsonl unchanged since the last passing gate),
          recorded-literals (3+ returned literals equal to values the tests expect, or code
          reading the recording), error-tests (new error paths no test names), and when
          configured pure-modules (#![forbid(unsafe_code)]) and write-scope (changed files) and port-sync (original changed without the port)
  --repeat N            run cargo test N times; a test failing in only some runs is reported as
                        intermittent (default 1)
  --runner R            test runner for gate: cargo|nextest|auto (default cargo)
  --skip LIST           omit checks: fmt,clippy,test (reported as skip, never as pass)
  --accept-fixture PATH protected file whose change the user approved (repeatable)
  --pure GLOB           module that must forbid unsafe code (repeatable; config gate.pure)
  --write-scope GLOB    files a change may touch (repeatable; config gate.write_scope)
  --original GLOB       original's files (repeatable; config gate.original); with --port, a change
                        to them needs a change under --port or a Port-Sync-Exempt commit trailer;
                        setting only one of the two fails port-sync
  --port GLOB           port's files (repeatable; config gate.port)
  --base REF            revision the write scope and port sync compare with (default HEAD)
  --cargo-arg ARG       extra argument for cargo clippy and cargo test (repeatable, e.g. --all-features)
  --gate-baseline FILE  test-count baseline (default ROOT/.rust-guardrails/gate-baseline.json);
                       rewritten after every passing gate unless --no-update-baseline is set;
                       its committed version counts too, so accepting fewer tests or changed
                       fixtures means committing it.
  --no-update-baseline check against the existing baseline without writing or updating it
                       (for parallel worktree workers and read-only CI)
  stalled               printed when 3 changes in a row did not reduce the failing items:
                       stop and show the user what still fails (history: .rust-guardrails/)

WATCH (watch [ROOT] [OPTIONS]):
  --changed-base REF    Git revision to diff against (default HEAD; falls back to full scan outside Git)
  --interval-ms N       poll interval in milliseconds (default 1000, >= 100)
  --once                run one cycle and exit
  --max-cycles N        stop after N cycles (>= 1)

STOP-HOOK (opt-in, Claude Code only; never builds or runs project code):
  stop-hook             read the hook input on stdin; ask Claude once per source state to run
                        `gate` when changed Rust files have no full pass on this exact source
  --settings            print the settings JSON that registers this binary

RULES (shared with rust-anything: one `- rule` bullet per line in REPO/rust/RULES.md):
  rules [ROOT]          print the project rules; agents follow every one
  --add TEXT            append a rule (repeatable; existing rules are not duplicated)

`gate`, `clippy` and `llvm-lines` BUILD the project (build scripts and proc-macros execute;
`gate` also runs its tests): use them on trusted code only. Nothing ever edits the audited
sources; `gate` writes only in ROOT/.rust-guardrails/ and `rules --add` only REPO/rust/RULES.md.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestRunner {
    Cargo,
    Nextest,
    Auto,
}

impl TestRunner {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "cargo" => Some(TestRunner::Cargo),
            "nextest" => Some(TestRunner::Nextest),
            "auto" => Some(TestRunner::Auto),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Report,
    Trace,
    Watch,
    Gate,
    Audit,
    Triage,
    BenchCompare,
    Topology,
    Explain,
    Rules,
    Doctor,
    Init,
    Help,
    Version,
}

#[derive(Debug, Clone)]
pub struct Opts {
    pub cmd: Cmd,
    pub config: Option<PathBuf>,
    pub project_config: Option<crate::config::ProjectConfig>,
    pub explicit: Vec<String>,
    pub write_baseline: Option<PathBuf>,
    pub debt_baseline: Option<PathBuf>,
    pub audit_json: Option<PathBuf>,
    pub root: PathBuf,
    pub rule: Option<String>,
    pub profile: Profile,
    pub hot: Vec<String>,
    pub exclude: Vec<String>,
    pub include_tests: bool,
    pub include_ignored: bool,
    pub changed_base: Option<String>,
    pub engine: EngineChoice,
    pub max_file_lines: usize,
    pub max_fn_lines: usize,
    pub max_fields: usize,
    pub max_methods: usize,
    /// trace: max call hops before flagging PINBALL_INDIRECTION (default 2).
    pub max_hops: usize,
    pub limit: usize,
    pub format: Option<String>,
    pub output: Option<PathBuf>,
    pub metadata: bool,
    pub clippy: bool,
    pub llvm_lines: bool,
    pub clippy_args: Vec<String>,
    pub llvm_lines_package: Option<String>,
    pub llvm_lines_file: Option<PathBuf>,
    pub llvm_top: usize,
    pub plan_limit: usize,
    pub fail_on: Option<Severity>,
    pub criterion: Option<PathBuf>,
    pub baseline: Option<String>,
    pub candidate: String,
    pub hyperfine: Option<(PathBuf, PathBuf)>,
    pub noise: f64,
    pub max_regression: Option<f64>,
    pub verbose: bool,
    pub jobs: Option<usize>,
    pub low_memory: bool,
    pub skip: Vec<String>,
    /// gate: how many times `cargo test` runs (intermittent failures).
    pub repeat: usize,
    /// gate: test runner (`cargo`, `nextest`, or `auto`).
    pub runner: TestRunner,
    /// watch: poll interval in milliseconds.
    pub interval_ms: u64,
    /// watch: run one cycle and exit.
    pub once: bool,
    /// watch: stop after N cycles.
    pub max_cycles: Option<usize>,
    pub cargo_args: Vec<String>,
    pub gate_baseline: Option<PathBuf>,
    /// gate: verify against existing baseline without writing updates (worker/CI mode).
    pub no_update_baseline: bool,
    pub add_rules: Vec<String>,
    pub force: bool,
    pub dry_run: bool,
    /// gate: globs a change may touch; empty means no write-scope check.
    pub write_scope: Vec<String>,
    /// gate: globs of the original's files; with `port`, enables the port-sync check.
    pub original: Vec<String>,
    /// gate: globs of the port's files.
    pub port: Vec<String>,
    /// gate: globs of modules that must carry `#![forbid(unsafe_code)]`.
    pub pure: Vec<String>,
    /// gate: fixture and snapshot globs to protect; `None` uses the defaults.
    pub fixtures: Option<Vec<String>>,
    /// gate: Git revision the write scope compares with (default: HEAD and the working tree).
    pub base: Option<String>,
    /// gate: protected files whose change the user approved for this run.
    pub accept_fixtures: Vec<String>,
}

impl Opts {
    fn new(cmd: Cmd) -> Self {
        Opts {
            cmd,
            config: None,
            project_config: None,
            explicit: vec![],
            write_baseline: None,
            debt_baseline: None,
            audit_json: None,
            root: PathBuf::from("."),
            rule: None,
            profile: Profile::Service,
            hot: vec![],
            exclude: vec![],
            include_tests: false,
            include_ignored: false,
            changed_base: None,
            engine: EngineChoice::Auto,
            max_file_lines: 1000,
            max_fn_lines: 80,
            max_fields: 15,
            max_methods: 30,
            max_hops: 2,
            limit: 30,
            format: None,
            output: None,
            metadata: true,
            clippy: false,
            llvm_lines: false,
            clippy_args: vec![],
            llvm_lines_package: None,
            llvm_lines_file: None,
            llvm_top: 10,
            plan_limit: 20,
            fail_on: None,
            criterion: None,
            baseline: None,
            candidate: "new".into(),
            hyperfine: None,
            noise: 2.0,
            max_regression: None,
            verbose: false,
            jobs: None,
            low_memory: false,
            skip: vec![],
            repeat: 1,
            runner: TestRunner::Cargo,
            interval_ms: 1000,
            once: false,
            max_cycles: None,
            cargo_args: vec![],
            gate_baseline: None,
            no_update_baseline: false,
            add_rules: vec![],
            force: false,
            dry_run: false,
            write_scope: vec![],
            original: vec![],
            port: vec![],
            pure: vec![],
            fixtures: None,
            base: None,
            accept_fixtures: vec![],
        }
    }

    pub fn format(&self) -> &str {
        self.format.as_deref().unwrap_or("text")
    }
}

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Opts, String> {
    let mut args = args.into_iter();
    let cmd = match args.next().as_deref() {
        None | Some("help" | "--help" | "-h") => return Ok(Opts::new(Cmd::Help)),
        Some("--version" | "-V" | "version") => return Ok(Opts::new(Cmd::Version)),
        Some("report") => Cmd::Report,
        Some("trace") => Cmd::Trace,
        Some("watch") => Cmd::Watch,
        Some("gate") => Cmd::Gate,
        Some("audit") => Cmd::Audit,
        Some("triage") => Cmd::Triage,
        Some("bench-compare") => Cmd::BenchCompare,
        Some("topology") => Cmd::Topology,
        Some("explain") => Cmd::Explain,
        Some("rules") => Cmd::Rules,
        Some("doctor") => Cmd::Doctor,
        Some("init") => Cmd::Init,
        Some(other) => return Err(format!("unknown command: {other} (see --help)")),
    };
    let mut o = Opts::new(cmd);
    let mut positional_set = false;
    let num = |v: String, flag: &str| v.parse::<usize>().map_err(|_| format!("invalid number for {flag}: {v}"));
    let pct = |v: String, flag: &str| v.parse::<f64>().ok().filter(|p| p.is_finite() && *p >= 0.0).ok_or(format!("invalid percentage for {flag}: {v}"));
    while let Some(a) = args.next() {
        if a.starts_with('-') {
            o.explicit.push(a.clone());
        }
        match a.as_str() {
            "--config" => o.config = Some(PathBuf::from(next(&mut args, &a)?)),
            "--write-baseline" => o.write_baseline = Some(PathBuf::from(next(&mut args, &a)?)),
            "--debt-baseline" => o.debt_baseline = Some(PathBuf::from(next(&mut args, &a)?)),
            "--audit-json" => o.audit_json = Some(PathBuf::from(next(&mut args, &a)?)),
            "--help" | "-h" => return Ok(Opts::new(Cmd::Help)),
            "--profile" => {
                let v = next(&mut args, &a)?;
                o.profile = Profile::parse(&v).ok_or(format!("invalid --profile: {v}"))?;
            }
            "--hot" => o.hot.push(next(&mut args, &a)?),
            "--exclude" => o.exclude.push(next(&mut args, &a)?),
            "--include-tests" => o.include_tests = true,
            "--include-ignored" => o.include_ignored = true,
            "--changed" => {
                if o.changed_base.is_none() {
                    o.changed_base = Some("HEAD".into());
                }
            }
            "--changed-base" => o.changed_base = Some(next(&mut args, &a)?),
            "--engine" => {
                let v = next(&mut args, &a)?;
                o.engine = EngineChoice::parse(&v).ok_or(format!("invalid --engine: {v}"))?;
            }
            "--max-file-lines" => o.max_file_lines = num(next(&mut args, &a)?, &a)?,
            "--max-fn-lines" => o.max_fn_lines = num(next(&mut args, &a)?, &a)?,
            "--max-fields" => o.max_fields = num(next(&mut args, &a)?, &a)?,
            "--max-methods" => o.max_methods = num(next(&mut args, &a)?, &a)?,
            "--max-hops" => o.max_hops = num(next(&mut args, &a)?, &a)?,
            "--limit" => o.limit = num(next(&mut args, &a)?, &a)?,
            "--plan-limit" => o.plan_limit = num(next(&mut args, &a)?, &a)?,
            "--llvm-top" => o.llvm_top = num(next(&mut args, &a)?, &a)?,
            "--format" => o.format = Some(next(&mut args, &a)?),
            "--output" | "-o" => o.output = Some(PathBuf::from(next(&mut args, &a)?)),
            "--no-metadata" => o.metadata = false,
            "--deep" => {
                o.clippy = true;
                o.llvm_lines = true;
            }
            "--with" => {
                for w in next(&mut args, &a)?.split(',').map(str::trim).filter(|w| !w.is_empty()) {
                    match w {
                        "clippy" => o.clippy = true,
                        "llvm-lines" | "llvm_lines" => o.llvm_lines = true,
                        "metadata" => o.metadata = true,
                        "all" => {
                            o.clippy = true;
                            o.llvm_lines = true;
                        }
                        other => return Err(format!("unknown analyzer in --with: {other} (clippy, llvm-lines, all)")),
                    }
                }
            }
            "--clippy-arg" => o.clippy_args.push(next(&mut args, &a)?),
            "--cargo-arg" => o.cargo_args.push(next(&mut args, &a)?),
            "--verbose" | "-v" => o.verbose = true,
            "--jobs" => {
                let v = next(&mut args, &a)?;
                o.jobs = Some(v.parse::<usize>().ok().filter(|n| *n >= 1).ok_or("--jobs needs a positive number")?);
            }
            "--low-memory" => o.low_memory = true,
            "--add" => o.add_rules.push(next(&mut args, &a)?),
            "--force" => o.force = true,
            "--dry-run" => o.dry_run = true,
            "--write-scope" => o.write_scope.push(next(&mut args, &a)?),
            "--original" => o.original.push(next(&mut args, &a)?),
            "--port" => o.port.push(next(&mut args, &a)?),
            "--pure" => o.pure.push(next(&mut args, &a)?),
            "--base" => o.base = Some(next(&mut args, &a)?),
            "--accept-fixture" => o.accept_fixtures.push(next(&mut args, &a)?.replace('\\', "/")),
            "--gate-baseline" => o.gate_baseline = Some(PathBuf::from(next(&mut args, &a)?)),
            "--no-update-baseline" => o.no_update_baseline = true,
            "--repeat" => {
                let v = next(&mut args, &a)?;
                o.repeat = v.parse::<usize>().ok().filter(|n| *n >= 1).ok_or("--repeat needs a positive number")?;
            }
            "--runner" => {
                let v = next(&mut args, &a)?;
                o.runner = TestRunner::parse(&v).ok_or(format!("invalid --runner: {v} (allowed: cargo, nextest, auto)"))?;
            }
            "--interval-ms" => {
                let v = next(&mut args, &a)?;
                o.interval_ms = v.parse::<u64>().ok().filter(|n| *n >= 100).ok_or("--interval-ms needs an integer >= 100")?;
            }
            "--once" => o.once = true,
            "--max-cycles" => {
                let v = next(&mut args, &a)?;
                o.max_cycles = Some(v.parse::<usize>().ok().filter(|n| *n >= 1).ok_or("--max-cycles needs a positive number")?);
            }
            "--skip" => {
                for s in next(&mut args, &a)?.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !crate::gate::SKIPPABLE.contains(&s) {
                        return Err(format!("unknown check in --skip: {s} (allowed: {})", crate::gate::SKIPPABLE.join(", ")));
                    }
                    o.skip.push(s.to_string());
                }
            }
            "--llvm-lines-package" => o.llvm_lines_package = Some(next(&mut args, &a)?),
            "--llvm-lines-file" => {
                o.llvm_lines_file = Some(PathBuf::from(next(&mut args, &a)?));
                o.llvm_lines = true;
            }
            "--fail-on" => {
                let v = next(&mut args, &a)?;
                o.fail_on = Some(Severity::parse(&v).ok_or(format!("invalid --fail-on: {v}"))?);
            }
            "--criterion" => o.criterion = Some(PathBuf::from(next(&mut args, &a)?)),
            "--baseline" => o.baseline = Some(next(&mut args, &a)?),
            "--candidate" => o.candidate = next(&mut args, &a)?,
            "--hyperfine" => {
                let b = next(&mut args, &a)?;
                let c = next(&mut args, "--hyperfine (CAND.json)")?;
                o.hyperfine = Some((PathBuf::from(b), PathBuf::from(c)));
            }
            "--noise" => o.noise = pct(next(&mut args, &a)?, &a)?,
            "--max-regression" => o.max_regression = Some(pct(next(&mut args, &a)?, &a)?),
            _ if !a.starts_with('-') && !positional_set => {
                positional_set = true;
                if o.cmd == Cmd::Explain {
                    o.rule = Some(a);
                } else {
                    o.root = PathBuf::from(a);
                }
            }
            _ => return Err(format!("unrecognized argument: {a}")),
        }
    }
    crate::config::apply(&mut o)?;
    validate(&o)?;
    Ok(o)
}

fn validate(o: &Opts) -> Result<(), String> {
    let formats: &[&str] = match o.cmd {
        Cmd::Report => &["text", "agent", "markdown", "md", "json", "sarif", "guardrails", "pr"],
        Cmd::Trace => &["text", "agent", "json"],
        Cmd::Gate => &["text", "json", "pr"],
        Cmd::Watch => &["text", "agent"],
        Cmd::Rules | Cmd::Doctor | Cmd::Init | Cmd::Audit | Cmd::Triage | Cmd::BenchCompare => &["text", "json"],
        _ => &["text"],
    };
    if !formats.contains(&o.format()) {
        return Err(format!("invalid --format for this command: {} (allowed: {})", o.format(), formats.join(", ")));
    }
    if o.cmd != Cmd::Rules && !o.add_rules.is_empty() {
        return Err("--add is only supported by rules".into());
    }
    if o.cmd != Cmd::Init && (o.force || o.dry_run) {
        return Err("--force and --dry-run are only supported by init".into());
    }
    let gate_only = !o.skip.is_empty()
        || !o.cargo_args.is_empty()
        || o.gate_baseline.is_some()
        || o.no_update_baseline
        || !o.write_scope.is_empty()
        || !o.original.is_empty()
        || !o.port.is_empty()
        || !o.pure.is_empty()
        || o.base.is_some()
        || o.repeat != 1
        || !o.accept_fixtures.is_empty();
    if o.cmd != Cmd::Gate && gate_only {
        return Err("--skip, --repeat, --cargo-arg, --gate-baseline, --no-update-baseline, --write-scope, --original, --port, --pure, --base and --accept-fixture are only supported by gate".into());
    }
    if o.cmd != Cmd::Gate && o.explicit.iter().any(|f| f == "--runner") {
        return Err("--runner is only supported by gate".into());
    }
    if o.cmd != Cmd::Watch && (o.once || o.max_cycles.is_some() || o.explicit.iter().any(|f| f == "--interval-ms")) {
        return Err("--interval-ms, --once and --max-cycles are only supported by watch".into());
    }
    if o.cmd != Cmd::Report && o.cmd != Cmd::Gate && (o.jobs.is_some() || o.low_memory) {
        return Err("--jobs and --low-memory are only supported by report and gate".into());
    }
    if !matches!(o.cmd, Cmd::Report | Cmd::Audit | Cmd::Triage | Cmd::Watch) && o.changed_base.is_some() {
        return Err("--changed and --changed-base are only supported by report, watch, audit and triage".into());
    }
    if o.changed_base.is_some() && o.write_baseline.is_some() {
        return Err("cannot combine --changed/--changed-base with --write-baseline".into());
    }
    if o.max_file_lines == 0 || o.max_fn_lines == 0 {
        return Err("--max-file-lines and --max-fn-lines must be positive".into());
    }
    if o.criterion.is_some() && o.baseline.is_none() {
        return Err("--criterion and --baseline must be used together".into());
    }
    if o.cmd != Cmd::Report && (o.write_baseline.is_some() || o.debt_baseline.is_some() || o.audit_json.is_some() || (o.baseline.is_some() && o.criterion.is_none())) {
        return Err("debt baselines and --audit-json are only supported by report".into());
    }
    if o.debt_baseline.is_some() && o.baseline.is_some() && o.criterion.is_none() {
        return Err("use --baseline or --debt-baseline for debt, not both".into());
    }
    if o.criterion.is_some() && o.hyperfine.is_some() {
        return Err("use either --criterion or --hyperfine, not both".into());
    }
    if o.cmd == Cmd::BenchCompare && o.criterion.is_none() && o.hyperfine.is_none() {
        return Err("bench-compare needs --criterion DIR --baseline NAME or --hyperfine BASE CAND".into());
    }
    Ok(())
}

fn next(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("missing value after {flag}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Opts, String> {
        parse(s.split_whitespace().map(String::from))
    }

    #[test]
    fn parses_report_options() {
        let o = p("report proj --profile engine --hot src/sim/* --with clippy --format markdown --fail-on high --criterion target/criterion --baseline main").unwrap();
        assert_eq!(o.cmd, Cmd::Report);
        assert_eq!(o.root, PathBuf::from("proj"));
        assert_eq!(o.profile, Profile::Engine);
        assert!(o.clippy && !o.llvm_lines && o.metadata);
        assert_eq!(o.fail_on, Some(Severity::High));
        assert_eq!(o.candidate, "new");
    }

    #[test]
    fn rejects_invalid_combinations() {
        assert!(p("audit . --format markdown").is_err());
        assert!(p("report . --criterion dir").is_err());
        assert!(p("bench-compare").is_err());
        assert!(p("report . --with magic").is_err());
        assert!(p("report a b").is_err());
        assert!(p("frobnicate").is_err());
    }

    #[test]
    fn repeat_needs_a_positive_number_and_gate() {
        assert_eq!(p("gate . --repeat 3").unwrap().repeat, 3);
        assert_eq!(p("gate .").unwrap().repeat, 1);
        assert_eq!(p("gate . --repeat 0").unwrap_err(), "--repeat needs a positive number");
        assert_eq!(p("gate . --repeat x").unwrap_err(), "--repeat needs a positive number");
        assert!(p("audit . --repeat 2").is_err());
    }

    #[test]
    fn explain_takes_rule() {
        let o = p("explain clone_in_loop").unwrap();
        assert_eq!((o.cmd, o.rule.as_deref()), (Cmd::Explain, Some("clone_in_loop")));
    }

    #[test]
    fn jobs_and_low_memory_parse_and_validate() {
        let r = p("report . --jobs 2 --low-memory").unwrap();
        assert_eq!((r.jobs, r.low_memory), (Some(2), true));
        let g = p("gate . --jobs 1").unwrap();
        assert_eq!((g.jobs, g.low_memory), (Some(1), false));
        assert_eq!(p("gate . --jobs 0").unwrap_err(), "--jobs needs a positive number");
        assert_eq!(p("report . --jobs x").unwrap_err(), "--jobs needs a positive number");
        assert_eq!(p("audit . --jobs 2").unwrap_err(), "--jobs and --low-memory are only supported by report and gate");
        assert_eq!(p("audit . --low-memory").unwrap_err(), "--jobs and --low-memory are only supported by report and gate");
    }

    #[test]
    fn changed_flags_parse_and_validate() {
        assert_eq!(p("report . --changed").unwrap().changed_base.as_deref(), Some("HEAD"));
        assert_eq!(p("report . --changed-base main").unwrap().changed_base.as_deref(), Some("main"));
        assert_eq!(p("report . --changed-base main --changed").unwrap().changed_base.as_deref(), Some("main"));
        assert_eq!(p("audit . --changed").unwrap().changed_base.as_deref(), Some("HEAD"));
        assert_eq!(p("triage . --changed-base HEAD~1").unwrap().changed_base.as_deref(), Some("HEAD~1"));
        assert!(p("gate . --changed").is_err());
        assert!(p("report . --changed --write-baseline b.json").is_err());
        assert!(p("report . --changed-base").is_err());
    }

    #[test]
    fn doctor_and_init_parse_and_validate() {
        assert_eq!(p("doctor . --format json").unwrap().cmd, Cmd::Doctor);
        let init = p("init . --profile library --force --dry-run --format json").unwrap();
        assert_eq!(init.cmd, Cmd::Init);
        assert!(init.force && init.dry_run);
        assert_eq!(init.profile, Profile::Library);
        assert_eq!(p("doctor . --force").unwrap_err(), "--force and --dry-run are only supported by init");
        assert_eq!(p("report . --dry-run").unwrap_err(), "--force and --dry-run are only supported by init");
    }

    #[test]
    fn runner_pr_format_and_watch_parse_and_validate() {
        assert_eq!(p("gate . --runner cargo").unwrap().runner, TestRunner::Cargo);
        assert_eq!(p("gate . --runner nextest").unwrap().runner, TestRunner::Nextest);
        assert_eq!(p("gate . --runner auto").unwrap().runner, TestRunner::Auto);
        assert_eq!(p("gate . --format pr").unwrap().format(), "pr");
        assert_eq!(p("report . --format pr").unwrap().format(), "pr");
        assert_eq!(p("gate . --runner bogus").unwrap_err(), "invalid --runner: bogus (allowed: cargo, nextest, auto)");
        assert_eq!(p("report . --runner cargo").unwrap_err(), "--runner is only supported by gate");

        let w = p("watch . --changed-base main --interval-ms 250 --once --max-cycles 2 --format agent").unwrap();
        assert_eq!(w.cmd, Cmd::Watch);
        assert_eq!(w.changed_base.as_deref(), Some("main"));
        assert_eq!(w.interval_ms, 250);
        assert!(w.once);
        assert_eq!(w.max_cycles, Some(2));
        assert_eq!(w.format(), "agent");
        assert_eq!(p("watch . --format json").unwrap_err(), "invalid --format for this command: json (allowed: text, agent)");
        assert_eq!(p("watch . --interval-ms 50").unwrap_err(), "--interval-ms needs an integer >= 100");
        assert_eq!(p("watch . --max-cycles 0").unwrap_err(), "--max-cycles needs a positive number");
        assert_eq!(p("report . --once").unwrap_err(), "--interval-ms, --once and --max-cycles are only supported by watch");
        assert_eq!(p("report . --interval-ms 200").unwrap_err(), "--interval-ms, --once and --max-cycles are only supported by watch");
        assert_eq!(p("report . --max-cycles 1").unwrap_err(), "--interval-ms, --once and --max-cycles are only supported by watch");
    }

    #[test]
    fn no_update_baseline_is_gate_only() {
        assert!(p("gate . --no-update-baseline").unwrap().no_update_baseline);
        assert!(!p("gate .").unwrap().no_update_baseline);
        assert!(p("report . --no-update-baseline").is_err());
    }
}
