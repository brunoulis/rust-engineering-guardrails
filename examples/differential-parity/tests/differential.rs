//! Differential test against the original's recorded behavior. Copy this file into a port
//! or a behavior-preserving refactor and change only `call`.
//!
//! - `cases.jsonl`: one recorded call per line, `{"fn", "args", "ok"}` or `{"fn", "args",
//!   "error"}` (the format rust-anything records).
//! - `known-diffs.jsonl`: intended differences, `{"fn", "args", "actual", "reason"}`, added
//!   only with the user's yes. A listed case passes only with exactly `actual`, and fails
//!   once it matches the original again, so a forgotten exception cannot hide a regression.
//!
//! Comparison is exact. Decide any float tolerance with the user before porting, and never
//! widen it to make a mismatch go away.

use serde_json::{json, Map, Value};

/// Runs one recorded call against the Rust code and returns its outcome in the recording's
/// shape: `{"ok": value}` or `{"error": message}`.
fn call(name: &str, args: &[Value]) -> Value {
    let text = |i: usize| {
        args.get(i)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("`{name}`: argument {i} is not a string"))
    };
    let outcome = |r: Result<Value, String>| match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    match name {
        "count_words" => outcome(Ok(differential_parity::count_words(text(0)).into())),
        "parse_level" => outcome(differential_parity::parse_level(text(0)).map(Value::from)),
        "slugify" => {
            // Run the stages one by one so a mismatch names the first stage that diverges.
            let title = text(0);
            let words = differential_parity::words(title);
            let lower = differential_parity::lower(&words);
            let slug = differential_parity::slug(&lower);
            outcome(Ok(
                json!({ "1-words": words, "2-lower": lower, "3-slug": slug }),
            ))
        }
        _ => panic!("no Rust function wired for `{name}`"),
    }
}

/// The outcome of a comparison. `matched + known == checked` when `problems` is empty.
struct Comparison {
    /// Cases compared.
    checked: usize,
    /// Cases equal to the original and not listed in `known-diffs.jsonl`.
    matched: usize,
    /// Listed cases that gave exactly their `actual`.
    known: usize,
    /// Every problem, so one run shows the whole picture.
    problems: Vec<String>,
}

/// A stand-in for a value in a problem when redacting: its length and the FNV-1a 64 hash of its
/// compact JSON text. Equal values give equal fingerprints, so a group keeps its members.
fn fingerprint(v: &Value) -> String {
    let text = v.to_string();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("len {} hash {hash:016x}", text.chars().count())
}

/// Compares every recorded case with the Rust result. With `redact`, every value in a problem
/// is shown as its fingerprint; function names, paths (object keys too) and kinds stay visible.
fn compare(
    cases: &str,
    known_diffs: &str,
    call: impl Fn(&str, &[Value]) -> Value,
    redact: bool,
) -> Comparison {
    let show = |v: &Value| {
        if redact {
            fingerprint(v)
        } else {
            v.to_string()
        }
    };
    let mut problems = Vec::new();
    let (mut matched, mut known_hits) = (0, 0);
    let parse = |file: &str, n: usize, line: &str| -> Option<Map<String, Value>> {
        match serde_json::from_str::<Value>(line) {
            Ok(Value::Object(o))
                if o.get("fn").is_some_and(Value::is_string)
                    && o.get("args").is_some_and(Value::is_array) =>
            {
                Some(o)
            }
            _ => None,
        }
        .or_else(|| {
            eprintln!("{file}:{n}: needs `fn` and `args`");
            None
        })
    };
    let key =
        |o: &Map<String, Value>| format!("{}{}", o["fn"].as_str().unwrap_or_default(), o["args"]);
    // Known differences by call, with their line and whether a recorded case used them.
    let mut known = Vec::new();
    for (i, line) in known_diffs
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let Some(entry) = parse("known-diffs.jsonl", i + 1, line) else {
            problems.push(format!("known-diffs.jsonl:{}: malformed entry", i + 1));
            continue;
        };
        if entry
            .get("reason")
            .and_then(Value::as_str)
            .is_none_or(|r| r.trim().is_empty())
        {
            problems.push(format!("known-diffs.jsonl:{}: needs a `reason`", i + 1));
        }
        known.push((
            key(&entry),
            entry.get("actual").cloned().unwrap_or(Value::Null),
            i + 1,
            false,
        ));
    }
    let mut checked = 0;
    // Unlisted mismatches grouped by where they first differ: one cause usually shows up in
    // many cases, so fix the largest group first instead of reading every failure.
    let mut mismatches: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    for (i, line) in cases
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let Some(mut case) = parse("cases.jsonl", i + 1, line) else {
            problems.push(format!("cases.jsonl:{}: malformed case", i + 1));
            continue;
        };
        let name = case["fn"].as_str().unwrap_or_default().to_string();
        let args = case["args"].as_array().cloned().unwrap_or_default();
        let id = key(&case);
        case.remove("fn");
        case.remove("args");
        let expected = Value::Object(case);
        let got = call(&name, &args);
        checked += 1;
        let shown = if redact {
            format!("{name}({})", fingerprint(&Value::Array(args)))
        } else {
            format!(
                "{name}({})",
                Value::Array(args)
                    .to_string()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
            )
        };
        match known.iter_mut().find(|k| k.0 == id) {
            Some(k) => {
                k.3 = true;
                if got == expected {
                    problems.push(format!(
                        "known-diffs.jsonl:{}: {shown} matches the original again; remove the line",
                        k.2
                    ));
                } else if got != k.1 {
                    problems.push(format!(
                        "known-diffs.jsonl:{}: {shown} now gives {}, listed {}",
                        k.2,
                        show(&got),
                        show(&k.1)
                    ));
                } else {
                    known_hits += 1;
                }
            }
            None if got != expected => {
                let (path, kind) = first_difference(&expected, &got, "$".into());
                let group = format!("{name} at {path}: {kind}");
                let example = format!(
                    "cases.jsonl:{} {shown}: original {}, Rust {}",
                    i + 1,
                    show(&expected),
                    show(&got)
                );
                mismatches.entry(group).or_insert_with(|| (0, example)).0 += 1;
            }
            None => matched += 1,
        }
    }
    let mut groups: Vec<_> = mismatches.into_iter().collect();
    groups.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0.cmp(&b.0)));
    for (group, (count, example)) in groups {
        problems.push(format!("{count} case(s): {group}; first {example}"));
    }
    for k in known.iter().filter(|k| !k.3) {
        problems.push(format!(
            "known-diffs.jsonl:{}: no recorded case for this call; remove the line",
            k.2
        ));
    }
    Comparison {
        checked,
        matched,
        known: known_hits,
        problems,
    }
}

/// Where two outcomes first differ: a JSON path and the kind of difference. Text reports the
/// first differing character, so a whole family of cases with the same cause shares a group.
fn first_difference(expected: &Value, got: &Value, path: String) -> (String, String) {
    match (expected, got) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                match (a.get(k), b.get(k)) {
                    (Some(x), Some(y)) if x == y => {}
                    (Some(x), Some(y)) => return first_difference(x, y, format!("{path}.{k}")),
                    (Some(_), None) => return (format!("{path}.{k}"), "missing in Rust".into()),
                    _ => return (format!("{path}.{k}"), "only in Rust".into()),
                }
            }
            (path, "equal".into())
        }
        // The index stays out of the path, so a stage that is wrong for many words (or many
        // cases) is one group named after the stage, not one group per position.
        (Value::Array(a), Value::Array(b)) => match a.iter().zip(b).position(|(x, y)| x != y) {
            Some(i) => first_difference(&a[i], &b[i], path),
            None => (path, format!("length {} vs {}", a.len(), b.len())),
        },
        (Value::String(a), Value::String(b)) => {
            let at = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
            (path, format!("text from char {at}"))
        }
        (Value::Number(_), Value::Number(_)) => (path, "number".into()),
        _ => (path, "type".into()),
    }
}

#[test]
fn rust_matches_the_original_except_known_diffs() {
    let cases = include_str!("../cases.jsonl");
    let known = include_str!("../known-diffs.jsonl");
    let redact = std::env::var("PARITY_REDACT").is_ok_and(|v| v == "1");
    let result = compare(cases, known, call, redact);
    let (checked, matched) = (result.checked, result.matched);
    assert!(
        result.problems.is_empty(),
        "{matched}/{checked} cases match; {} difference(s), largest group first:\n{}\nFix one group \
         and rerun: a fix can reveal differences the first one hid, so fewer matches after a fix \
         is not by itself a regression.",
        result.problems.len(),
        result.problems.join("\n")
    );
    assert_eq!(
        checked,
        cases.lines().filter(|l| !l.trim().is_empty()).count()
    );
    assert_eq!(result.matched + result.known, result.checked);
}

// The checks below exercise `compare` itself with an in-memory recording.

const CASES: &str = "{\"fn\": \"count_words\", \"args\": [\"a\\u00a0b\"], \"ok\": 1}\n{\"fn\": \"count_words\", \"args\": [\"x y\"], \"ok\": 2}\n";
const KNOWN: &str = "{\"fn\": \"count_words\", \"args\": [\"a\\u00a0b\"], \"actual\": {\"ok\": 2}, \"reason\": \"approved\"}\n";

#[test]
fn a_known_diff_that_no_longer_differs_fails() {
    // An implementation that went back to the original's behavior for that case.
    let original = |_: &str, args: &[Value]| json!({ "ok": args[0].as_str().map_or(0, |s| s.split_ascii_whitespace().count()) });
    let problems = compare(CASES, KNOWN, original, false).problems;
    assert_eq!(problems, ["known-diffs.jsonl:1: count_words(\"a\u{a0}b\") matches the original again; remove the line"]);
}

#[test]
fn a_known_diff_must_keep_its_listed_result() {
    let other = |_: &str, _: &[Value]| json!({ "ok": 3 });
    let problems = compare(CASES, KNOWN, other, false).problems;
    assert!(problems[0].starts_with("known-diffs.jsonl:1: count_words(\"a\u{a0}b\") now gives {\"ok\":3}, listed {\"ok\":2}"), "{problems:?}");
    assert!(
        problems[1] == "1 case(s): count_words at $.ok: number; first cases.jsonl:2 count_words(\"x y\"): original {\"ok\":2}, Rust {\"ok\":3}",
        "{problems:?}"
    );
}

#[test]
fn mismatches_are_grouped_by_where_they_first_differ() {
    let cases = "{\"fn\": \"slug\", \"args\": [\"A b\"], \"ok\": \"a-b\"}\n\
                 {\"fn\": \"slug\", \"args\": [\"C d\"], \"ok\": \"c-d\"}\n\
                 {\"fn\": \"slug\", \"args\": [\"\"], \"error\": \"ValueError: empty\"}\n";
    // A port that forgot to lowercase, and returns an empty string instead of the error.
    let port = |_: &str, args: &[Value]| match args[0].as_str() {
        Some("") => json!({ "ok": "" }),
        Some(s) => json!({ "ok": s.replace(' ', "-") }),
        None => Value::Null,
    };
    let problems = compare(cases, "", port, false).problems;
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].starts_with(
            "2 case(s): slug at $.ok: text from char 0; first cases.jsonl:1 slug(\"A b\")"
        ),
        "{problems:?}"
    );
    assert!(
        problems[1].starts_with("1 case(s): slug at $.error: missing in Rust;"),
        "{problems:?}"
    );
}

#[test]
fn stale_or_unexplained_entries_fail() {
    let problems = compare(
        "",
        "{\"fn\": \"gone\", \"args\": [], \"actual\": {\"ok\": 0}, \"reason\": \" \"}\n",
        call,
        false,
    )
    .problems;
    assert_eq!(
        problems,
        [
            "known-diffs.jsonl:1: needs a `reason`",
            "known-diffs.jsonl:1: no recorded case for this call; remove the line"
        ]
    );
}

#[test]
fn first_divergent_stage_is_named() {
    // A port whose `lower` stage keeps case: stage 1 is right, stage 2 is the first to differ.
    let no_lowering = |name: &str, args: &[Value]| {
        if name != "slugify" {
            return call(name, args);
        }
        let words: Vec<String> = args[0]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .map(String::from)
            .collect();
        json!({ "ok": { "1-words": words, "2-lower": words, "3-slug": words.join("-") } })
    };
    let result = compare(
        include_str!("../cases.jsonl"),
        include_str!("../known-diffs.jsonl"),
        no_lowering,
        false,
    );
    assert_eq!(result.problems.len(), 1, "{:?}", result.problems);
    assert!(
        result.problems[0].starts_with("3 case(s): slugify at $.ok.2-lower: "),
        "{:?}",
        result.problems
    );
}

#[test]
fn match_rate_counts_matched_known_and_checked() {
    // One case matches, one is the listed difference, one is a real mismatch.
    let port = |_: &str, args: &[Value]| json!({ "ok": args[0].as_str().map_or(0, |s| s.split_whitespace().count()) });
    let cases = format!("{CASES}{{\"fn\": \"count_words\", \"args\": [\"z\"], \"ok\": 2}}\n");
    let result = compare(&cases, KNOWN, port, false);
    assert_eq!((result.checked, result.matched, result.known), (3, 1, 1));
    assert_eq!(result.problems.len(), 1, "{:?}", result.problems);
}

#[test]
fn redacted_output_has_no_values() {
    let cases = "{\"fn\": \"count_words\", \"args\": [\"secret value\"], \"ok\": 1}\n";
    let port = |_: &str, _: &[Value]| json!({ "ok": 2 });
    let problems = compare(cases, "", port, true).problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("count_words at $.ok: number"),
        "{problems:?}"
    );
    assert!(problems[0].contains("len "), "{problems:?}");
    assert!(!problems[0].contains("secret"), "{problems:?}");
}
