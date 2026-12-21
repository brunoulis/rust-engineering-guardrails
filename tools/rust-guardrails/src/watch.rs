//! `watch`: incremental polling watcher for fast edit-audit loops (stdlib-only).
//! Scans only files changed against Git (`--changed-base`, default `HEAD`), falling
//! back cleanly to full source discovery outside a Git work tree.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::cli::Opts;
use crate::model::{AnalyzerRun, Finding, Severity};
use crate::report::{self, Report};
use crate::scan::{self, ScanConfig};
use crate::scope;
use crate::{config, fail_code, rules};

/// Identity of a finding for delta reporting across watch cycles.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FindingKey {
    pub severity: Severity,
    pub rule: String,
    pub file: String,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchDelta {
    pub added: Vec<(FindingKey, usize)>,
    pub resolved: Vec<(FindingKey, usize)>,
    pub unchanged: usize,
}

pub(crate) fn count_findings(findings: &[Finding]) -> BTreeMap<FindingKey, usize> {
    let mut map = BTreeMap::new();
    for f in findings {
        let key = FindingKey { severity: f.severity, rule: f.rule.clone(), file: f.file.clone(), line: f.line, message: f.message.clone() };
        *map.entry(key).or_default() += 1;
    }
    map
}

pub(crate) fn compute_delta(prev: &BTreeMap<FindingKey, usize>, curr: &BTreeMap<FindingKey, usize>) -> WatchDelta {
    let mut added = Vec::new();
    let mut resolved = Vec::new();
    let mut unchanged = 0usize;

    for (key, &curr_n) in curr {
        let prev_n = prev.get(key).copied().unwrap_or(0);
        unchanged += curr_n.min(prev_n);
        if curr_n > prev_n {
            added.push((key.clone(), curr_n - prev_n));
        }
    }
    for (key, &prev_n) in prev {
        let curr_n = curr.get(key).copied().unwrap_or(0);
        if prev_n > curr_n {
            resolved.push((key.clone(), prev_n - curr_n));
        }
    }
    // Highest severity first, then deterministic path/line/rule order.
    added.sort_by(|(a, _), (b, _)| b.severity.cmp(&a.severity).then(a.file.cmp(&b.file)).then(a.line.cmp(&b.line)).then(a.rule.cmp(&b.rule)));
    resolved.sort_by(|(a, _), (b, _)| b.severity.cmp(&a.severity).then(a.file.cmp(&b.file)).then(a.line.cmp(&b.line)).then(a.rule.cmp(&b.rule)));
    WatchDelta { added, resolved, unchanged }
}

/// FNV-1a 64-bit fingerprint over selected relative paths and their contents.
fn fingerprint(root: &Path, exclude: &[String], include_ignored: bool, changed_base: Option<&str>) -> (u64, bool) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    let mut used_git = false;
    let paths: Vec<String> = match changed_base.map(|base| scope::changed_files(root, base)) {
        Some(Ok(set)) => {
            used_git = true;
            set.into_iter().filter(|p| p.ends_with(".rs") || p.ends_with("Cargo.toml")).collect()
        }
        Some(Err(_)) | None => match scope::discover(root, exclude, include_ignored) {
            Ok(inv) => {
                let mut rels: Vec<String> = inv.files.iter().filter_map(|p| p.strip_prefix(root).ok()).map(|r| r.to_string_lossy().replace('\\', "/")).collect();
                rels.sort();
                rels
            }
            Err(_) => Vec::new(),
        },
    };
    let unique: BTreeSet<String> = paths.into_iter().collect();
    for rel in unique {
        feed(rel.as_bytes());
        feed(&[0]);
        match fs::read(root.join(&rel)) {
            Ok(bytes) => {
                feed(&[1]);
                feed(&bytes);
            }
            Err(_) => feed(&[2]),
        }
        feed(&[0]);
    }
    (hash, used_git)
}

fn render_delta(cycle: usize, delta: &WatchDelta, scope_note: &str) -> String {
    let added_total: usize = delta.added.iter().map(|(_, n)| *n).sum();
    let resolved_total: usize = delta.resolved.iter().map(|(_, n)| *n).sum();
    let mut out = String::new();
    let _ = writeln!(out, "[watch cycle {cycle}] +{added_total} new, -{resolved_total} resolved, {} unchanged ({scope_note})", delta.unchanged);
    if delta.added.is_empty() && delta.resolved.is_empty() {
        let _ = writeln!(out, "no finding changes");
        return out;
    }
    for (k, n) in &delta.added {
        let fix = rules::get(&k.rule).map_or_else(|| k.message.clone(), |r| r.minimal.to_string());
        let fix = crate::model::excerpt(&fix, 110);
        let mult = if *n > 1 { format!(" (x{n})") } else { String::new() };
        let _ = writeln!(out, "+ {:<7} {} {}:{}{mult} -> {fix}", k.severity.as_str(), k.rule, k.file, k.line);
    }
    for (k, n) in &delta.resolved {
        let mult = if *n > 1 { format!(" (x{n})") } else { String::new() };
        let _ = writeln!(out, "- {:<7} {} {}:{}{mult}", k.severity.as_str(), k.rule, k.file, k.line);
    }
    out
}

pub fn run(o: &Opts, base_scan: &ScanConfig) -> Result<i32, String> {
    let requested_base = o.changed_base.as_deref().unwrap_or("HEAD");
    let use_agent = o.format.as_deref().unwrap_or("agent") == "agent";
    let limit = if o.explicit.iter().any(|f| f == "--limit") { o.limit } else { 10 };
    let max_cycles = if o.once { Some(1) } else { o.max_cycles };
    let interval = Duration::from_millis(o.interval_ms);

    let mut cycle = 0usize;
    let mut prev_fp: Option<u64> = None;
    let mut prev_counts: Option<BTreeMap<FindingKey, usize>> = None;
    let mut last_code = 0i32;
    let mut warned_fallback = false;

    loop {
        let (fp, git_ok) = fingerprint(&o.root, &base_scan.exclude, base_scan.include_ignored, Some(requested_base));
        if prev_fp == Some(fp) {
            if let Some(max) = max_cycles {
                if cycle >= max {
                    break;
                }
            }
            thread::sleep(interval);
            continue;
        }
        prev_fp = Some(fp);
        cycle += 1;

        let effective_base = git_ok.then(|| requested_base.to_string());
        let scan_cfg = ScanConfig { changed_base: effective_base.clone(), ..base_scan.clone() };
        let scan_res = scan::run(&scan_cfg)?;
        let scope_note = if git_ok {
            format!("changed vs {requested_base}")
        } else {
            if !warned_fallback {
                warned_fallback = true;
                eprintln!("[watch] Git unavailable or not a work tree; falling back to full source scan");
            }
            "full scan fallback".to_string()
        };

        let mut findings = scan_res.findings;
        let exceptions = config::exception_indices(o, &findings);
        let root_str = o.root.display().to_string();
        let (plan, plan_omitted) = report::build_plan(&findings, &root_str, o.plan_limit);
        let detail = format!("{} engine, {} files; {}", scan_res.engine, scan_res.files_scanned, scope_note);
        let rep = Report {
            root: root_str,
            profile: o.profile,
            engine: scan_res.engine,
            files_scanned: scan_res.files_scanned,
            lines_scanned: scan_res.lines_scanned,
            analyzers: vec![AnalyzerRun::ran("source", detail)],
            findings: std::mem::take(&mut findings),
            baseline: None,
            exceptions,
            project_profile: config::review_context(o),
            bench: None,
            plan,
            plan_omitted,
            incremental_scope: effective_base,
        };
        let curr_counts = count_findings(&rep.findings);
        let out = match &prev_counts {
            None => {
                let body = if use_agent { rep.to_agent(limit, o.verbose, o.fail_on) } else { rep.to_text(limit) };
                format!("[watch cycle {cycle}] ({scope_note})\n{body}")
            }
            Some(prev) => {
                let delta = compute_delta(prev, &curr_counts);
                render_delta(cycle, &delta, &scope_note)
            }
        };
        crate::emit(o, &out)?;
        last_code = fail_code(o.fail_on, rep.max_severity());
        prev_counts = Some(curr_counts);

        if let Some(max) = max_cycles {
            if cycle >= max {
                break;
            }
        }
        thread::sleep(interval);
    }
    Ok(last_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, Confidence};

    fn finding(rule: &'static str, sev: Severity, file: &str, line: usize, msg: &str) -> Finding {
        Finding::new(rule, Category::Ownership, sev, Confidence::Syntactic).at(file, line).msg(msg)
    }

    #[test]
    fn compute_delta_reports_added_resolved_and_unchanged() {
        let prev = count_findings(&[
            finding("clone_in_loop", Severity::Medium, "src/a.rs", 10, "clone"),
            finding("unwrap_in_non_test", Severity::High, "src/b.rs", 20, "unwrap"),
            finding("clone_in_loop", Severity::Medium, "src/a.rs", 10, "clone"),
        ]);
        let curr = count_findings(&[finding("clone_in_loop", Severity::Medium, "src/a.rs", 10, "clone"), finding("sync_lock_in_async", Severity::High, "src/c.rs", 5, "lock")]);
        let delta = compute_delta(&prev, &curr);
        assert_eq!(delta.unchanged, 1);
        assert_eq!(delta.added.len(), 1);
        assert_eq!(delta.added[0].0.rule, "sync_lock_in_async");
        assert_eq!(delta.added[0].1, 1);
        assert_eq!(delta.resolved.len(), 2);
        // Sorted by severity desc: High unwrap before Medium clone
        assert_eq!(delta.resolved[0].0.rule, "unwrap_in_non_test");
        assert_eq!(delta.resolved[1].0.rule, "clone_in_loop");
        assert_eq!(delta.resolved[1].1, 1);
        let rendered = render_delta(2, &delta, "changed vs HEAD");
        assert!(rendered.contains("[watch cycle 2] +1 new, -2 resolved, 1 unchanged"));
        assert!(rendered.contains("+ high    sync_lock_in_async src/c.rs:5"));
        assert!(rendered.contains("- high    unwrap_in_non_test src/b.rs:20"));
    }

    #[test]
    fn compute_delta_no_changes_message() {
        let map = count_findings(&[finding("clone_in_loop", Severity::Medium, "src/a.rs", 1, "c")]);
        let delta = compute_delta(&map, &map);
        assert_eq!(delta.unchanged, 1);
        assert!(delta.added.is_empty() && delta.resolved.is_empty());
        assert!(render_delta(3, &delta, "changed vs HEAD").contains("no finding changes"));
    }
}
