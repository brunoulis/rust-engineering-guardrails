//! Read-only handler/route call-hop tracer (`rust-guardrails trace`).
//! Maps HTTP routes (Axum/Actix) and `handle_*` entry points across local calls
//! to surface multi-file `PINBALL_INDIRECTION`.

use std::path::Path;

use crate::cli::Opts;
use crate::json::Value;

#[cfg_attr(not(feature = "ast"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct EntryTrace {
    pub label: String,
    pub file: String,
    pub line: usize,
    pub max_hops: usize,
    pub files_touched: Vec<String>,
    pub chain: Vec<String>,
    pub flags: Vec<String>,
}

#[cfg_attr(not(feature = "ast"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct TraceReport {
    pub root: String,
    pub files_inspected: usize,
    pub max_hops_limit: usize,
    pub entries: Vec<EntryTrace>,
    pub pinball_count: usize,
}

pub fn run_cli(o: &Opts) -> Result<i32, String> {
    if !o.root.is_dir() {
        return Err(format!("root must be a directory: {}", o.root.display()));
    }
    let report = run(&o.root, &o.exclude, o.include_ignored, o.max_hops)?;
    let out = match o.format() {
        "json" => render_json(&report),
        "agent" => render_agent(&report),
        _ => render_text(&report),
    };
    crate::emit(o, &out)?;
    Ok(0)
}

#[cfg(not(feature = "ast"))]
pub fn run(_root: &Path, _exclude: &[String], _include_ignored: bool, _max_hops: usize) -> Result<TraceReport, String> {
    Err("`trace` requires the `ast` feature; rebuild without `--no-default-features`".into())
}

#[cfg(feature = "ast")]
pub fn run(root: &Path, exclude: &[String], include_ignored: bool, max_hops_limit: usize) -> Result<TraceReport, String> {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use syn::visit::{self, Visit};

    #[derive(Clone)]
    struct FnNode {
        key: String,
        file: String,
        owner: String,
        name: String,
        callees: Vec<(Option<String>, String)>,
    }

    struct RawEntry {
        label: String,
        file: String,
        line: usize,
        handler_name: String,
    }

    struct Collector<'a> {
        rel: &'a str,
        current_impl: Option<String>,
        fns: Vec<FnNode>,
        entries: Vec<RawEntry>,
    }

    const IGNORED_STD_METHODS: &[&str] = &[
        "new",
        "default",
        "clone",
        "into",
        "from",
        "ok",
        "err",
        "unwrap",
        "expect",
        "map",
        "map_err",
        "and_then",
        "or_else",
        "ok_or",
        "ok_or_else",
        "iter",
        "into_iter",
        "collect",
        "push",
        "pop",
        "insert",
        "remove",
        "len",
        "is_empty",
        "to_string",
        "to_owned",
        "as_str",
        "as_ref",
        "as_mut",
        "fmt",
        "eq",
        "ne",
        "cmp",
        "hash",
        "drop",
        "get",
        "set",
        "add",
        "contains",
        "trim",
        "split",
    ];

    fn receiver_hint(expr: &syn::Expr) -> Option<String> {
        match expr {
            syn::Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string().to_ascii_lowercase()),
            syn::Expr::Field(f) => match &f.member {
                syn::Member::Named(id) => Some(id.to_string().to_ascii_lowercase()),
                _ => None,
            },
            syn::Expr::Paren(p) => receiver_hint(&p.expr),
            _ => None,
        }
    }

    fn collect_calls(block: &syn::Block) -> Vec<(Option<String>, String)> {
        struct CallFinder {
            calls: Vec<(Option<String>, String)>,
        }
        impl<'ast> Visit<'ast> for CallFinder {
            fn visit_item(&mut self, _: &'ast syn::Item) {}
            fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
                if let syn::Expr::Path(p) = &*c.func {
                    if let Some(seg) = p.path.segments.last() {
                        let name = seg.ident.to_string();
                        if !name.starts_with(|ch: char| ch.is_ascii_uppercase()) && !IGNORED_STD_METHODS.contains(&name.as_str()) {
                            let hint = (p.path.segments.len() >= 2).then(|| p.path.segments[p.path.segments.len() - 2].ident.to_string().to_ascii_lowercase());
                            self.calls.push((hint, name));
                        }
                    }
                }
                visit::visit_expr_call(self, c);
            }
            fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
                let name = m.method.to_string();
                if !IGNORED_STD_METHODS.contains(&name.as_str()) {
                    self.calls.push((receiver_hint(&m.receiver), name));
                }
                visit::visit_expr_method_call(self, m);
            }
        }
        let mut f = CallFinder { calls: Vec::new() };
        f.visit_block(block);
        f.calls
    }

    fn extract_route_handlers(expr: &syn::Expr, out: &mut Vec<(String, String)>) {
        const HTTP_VERBS: &[&str] = &["get", "post", "put", "patch", "delete", "any"];
        match expr {
            syn::Expr::Call(c) => {
                if let syn::Expr::Path(p) = &*c.func {
                    if let Some(seg) = p.path.segments.last() {
                        let verb = seg.ident.to_string();
                        if HTTP_VERBS.contains(&verb.as_str()) {
                            if let Some(syn::Expr::Path(hp)) = c.args.first() {
                                if let Some(hseg) = hp.path.segments.last() {
                                    out.push((verb.to_uppercase(), hseg.ident.to_string()));
                                }
                            }
                        }
                    }
                }
            }
            syn::Expr::MethodCall(m) => {
                extract_route_handlers(&m.receiver, out);
                let verb = m.method.to_string();
                if HTTP_VERBS.contains(&verb.as_str()) {
                    if let Some(syn::Expr::Path(hp)) = m.args.first() {
                        if let Some(hseg) = hp.path.segments.last() {
                            out.push((verb.to_uppercase(), hseg.ident.to_string()));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn actix_route_attr(attrs: &[syn::Attribute]) -> Option<(String, String)> {
        const HTTP_VERBS: &[&str] = &["get", "post", "put", "patch", "delete"];
        for a in attrs {
            let Some(seg) = a.path().segments.last() else { continue };
            let verb = seg.ident.to_string();
            if !HTTP_VERBS.contains(&verb.as_str()) {
                continue;
            }
            if let syn::Meta::List(l) = &a.meta {
                if let Ok(lit) = l.parse_args::<syn::LitStr>() {
                    return Some((verb.to_uppercase(), lit.value()));
                }
            }
        }
        None
    }

    fn is_test_item(attrs: &[syn::Attribute]) -> bool {
        attrs.iter().any(|a| {
            a.path().segments.last().is_some_and(|s| s.ident == "test" || s.ident == "bench")
                || (a.path().is_ident("cfg") && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().trim() == "test"))
        })
    }

    impl<'ast> Visit<'ast> for Collector<'_> {
        fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
            if !is_test_item(&m.attrs) {
                visit::visit_item_mod(self, m);
            }
        }
        fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
            if is_test_item(&f.attrs) {
                return;
            }
            let name = f.sig.ident.to_string();
            let line = f.sig.fn_token.span.start().line;
            let callees = collect_calls(&f.block);
            self.fns.push(FnNode { key: format!("{}::{name}", self.rel), file: self.rel.to_string(), owner: String::new(), name: name.clone(), callees });
            if let Some((verb, path)) = actix_route_attr(&f.attrs) {
                self.entries.push(RawEntry { label: format!("{verb} {path}"), file: self.rel.to_string(), line, handler_name: name });
            } else if name.starts_with("handle_") && matches!(f.vis, syn::Visibility::Public(_)) {
                self.entries.push(RawEntry { label: format!("FN {name}"), file: self.rel.to_string(), line, handler_name: name });
            }
            visit::visit_item_fn(self, f);
        }
        fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
            if is_test_item(&i.attrs) {
                return;
            }
            let prev = self.current_impl.take();
            self.current_impl = match &*i.self_ty {
                syn::Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
                _ => None,
            };
            visit::visit_item_impl(self, i);
            self.current_impl = prev;
        }
        fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
            if is_test_item(&f.attrs) {
                return;
            }
            let name = f.sig.ident.to_string();
            let callees = collect_calls(&f.block);
            let owner = self.current_impl.as_deref().unwrap_or("impl");
            self.fns.push(FnNode { key: format!("{}::{owner}::{name}", self.rel), file: self.rel.to_string(), owner: owner.to_ascii_lowercase(), name, callees });
            visit::visit_impl_item_fn(self, f);
        }
        fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
            if m.method == "route" && m.args.len() >= 2 {
                if let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(path_lit), .. }) = &m.args[0] {
                    let mut handlers = Vec::new();
                    extract_route_handlers(&m.args[1], &mut handlers);
                    let line = m.method.span().start().line;
                    for (verb, handler_name) in handlers {
                        self.entries.push(RawEntry { label: format!("{verb} {}", path_lit.value()), file: self.rel.to_string(), line, handler_name });
                    }
                }
            }
            visit::visit_expr_method_call(self, m);
        }
    }

    let inventory = crate::scope::discover(root, exclude, include_ignored)?;
    let mut all_fns: Vec<FnNode> = Vec::new();
    let mut raw_entries: Vec<RawEntry> = Vec::new();
    let mut files_inspected = 0usize;

    for path in inventory.files.into_iter().filter(|p| p.extension().is_some_and(|x| x == "rs")) {
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        if crate::glob::any(exclude, &rel) || crate::scan::is_test_path(&rel) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else { continue };
        let Ok(parsed) = syn::parse_file(&content) else { continue };
        if is_test_item(&parsed.attrs) {
            continue;
        }
        files_inspected += 1;
        let mut c = Collector { rel: &rel, current_impl: None, fns: Vec::new(), entries: Vec::new() };
        c.visit_file(&parsed);
        all_fns.extend(c.fns);
        raw_entries.extend(c.entries);
    }

    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, f) in all_fns.iter().enumerate() {
        by_name.entry(f.name.clone()).or_default().push(idx);
    }

    fn resolve_entry(by_name: &BTreeMap<String, Vec<usize>>, all_fns: &[FnNode], name: &str, prefer_file: &str) -> Option<usize> {
        let list = by_name.get(name)?;
        list.iter().copied().find(|&i| all_fns[i].file == prefer_file).or_else(|| list.first().copied())
    }

    fn resolve_callee(by_name: &BTreeMap<String, Vec<usize>>, all_fns: &[FnNode], hint: Option<&str>, name: &str, from_file: &str, visited: &BTreeSet<String>) -> Option<usize> {
        let list = by_name.get(name)?;
        if let Some(h) = hint {
            if let Some(&idx) = list.iter().find(|&&i| !visited.contains(&all_fns[i].key) && (all_fns[i].owner.contains(h) || all_fns[i].file.to_ascii_lowercase().contains(h))) {
                return Some(idx);
            }
        }
        // Prefer an unvisited target in a distinct file to follow cross-layer same-name calls.
        list.iter()
            .copied()
            .find(|&i| all_fns[i].file != from_file && !visited.contains(&all_fns[i].key))
            .or_else(|| list.iter().copied().find(|&i| !visited.contains(&all_fns[i].key)))
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        idx: usize,
        depth: usize,
        all_fns: &[FnNode],
        by_name: &BTreeMap<String, Vec<usize>>,
        visited: &mut BTreeSet<String>,
        files: &mut BTreeSet<String>,
        best_hops: &mut usize,
        best_chain: &mut Vec<String>,
        cur_chain: &mut Vec<String>,
        visits: &mut usize,
    ) {
        const MAX_DEPTH: usize = 8;
        const MAX_VISITS: usize = 256;
        if *visits >= MAX_VISITS {
            return;
        }
        *visits += 1;
        let node = &all_fns[idx];
        files.insert(node.file.clone());
        cur_chain.push(format!("{} ({})", node.name, node.file));
        if depth > *best_hops {
            *best_hops = depth;
            *best_chain = cur_chain.clone();
        }
        if depth < MAX_DEPTH {
            for (hint, callee) in &node.callees {
                if *visits >= MAX_VISITS {
                    break;
                }
                if let Some(next) = resolve_callee(by_name, all_fns, hint.as_deref(), callee, &node.file, visited) {
                    let key = all_fns[next].key.clone();
                    if visited.insert(key.clone()) {
                        walk(next, depth + 1, all_fns, by_name, visited, files, best_hops, best_chain, cur_chain, visits);
                        visited.remove(&key);
                    }
                }
            }
        }
        cur_chain.pop();
    }

    let mut entries = Vec::new();
    let mut pinball_count = 0usize;
    for raw in raw_entries {
        let mut files = BTreeSet::new();
        files.insert(raw.file.clone());
        let mut best_hops = 0usize;
        let mut best_chain = vec![format!("{} ({})", raw.handler_name, raw.file)];
        if let Some(start_idx) = resolve_entry(&by_name, &all_fns, &raw.handler_name, &raw.file) {
            let mut visited = BTreeSet::new();
            visited.insert(all_fns[start_idx].key.clone());
            let mut cur_chain = Vec::new();
            let mut visits = 0usize;
            walk(start_idx, 0, &all_fns, &by_name, &mut visited, &mut files, &mut best_hops, &mut best_chain, &mut cur_chain, &mut visits);
        }
        let files_touched: Vec<String> = files.into_iter().collect();
        let mut flags = Vec::new();
        if best_hops > max_hops_limit || files_touched.len() >= 4 {
            flags.push("PINBALL_INDIRECTION".to_string());
            pinball_count += 1;
        }
        entries.push(EntryTrace { label: raw.label, file: raw.file, line: raw.line, max_hops: best_hops, files_touched, chain: best_chain, flags });
    }

    Ok(TraceReport { root: root.display().to_string(), files_inspected, max_hops_limit, entries, pinball_count })
}

fn render_agent(r: &TraceReport) -> String {
    let mut out = format!("trace: {} entries, {} pinball (max-hops={}, files={})\n", r.entries.len(), r.pinball_count, r.max_hops_limit, r.files_inspected);
    for e in &r.entries {
        let flag = if e.flags.is_empty() { "OK".into() } else { e.flags.join(",") };
        out.push_str(&format!("  [{flag}] {} ({}:{}) hops={} files={} chain={}\n", e.label, e.file, e.line, e.max_hops, e.files_touched.len(), e.chain.join(" -> ")));
    }
    out
}

fn render_text(r: &TraceReport) -> String {
    let mut out = format!(
        "rust-guardrails trace — {}\nfiles inspected: {} | entries: {} | pinball: {} (max-hops {})\n",
        r.root,
        r.files_inspected,
        r.entries.len(),
        r.pinball_count,
        r.max_hops_limit
    );
    for e in &r.entries {
        let flags = if e.flags.is_empty() { "none".into() } else { e.flags.join(", ") };
        out.push_str(&format!(
            "\n{} ({}:{})\n  hops: {} | files: {} | flags: {}\n  chain: {}\n",
            e.label,
            e.file,
            e.line,
            e.max_hops,
            e.files_touched.len(),
            flags,
            e.chain.join(" -> ")
        ));
    }
    out
}

fn render_json(r: &TraceReport) -> String {
    let entries: Vec<Value> = r
        .entries
        .iter()
        .map(|e| {
            Value::Obj(vec![
                ("label".into(), Value::Str(e.label.clone())),
                ("file".into(), Value::Str(e.file.clone())),
                ("line".into(), Value::Num(e.line as f64)),
                ("maxHops".into(), Value::Num(e.max_hops as f64)),
                ("filesTouched".into(), Value::Arr(e.files_touched.iter().cloned().map(Value::Str).collect())),
                ("chain".into(), Value::Arr(e.chain.iter().cloned().map(Value::Str).collect())),
                ("flags".into(), Value::Arr(e.flags.iter().cloned().map(Value::Str).collect())),
            ])
        })
        .collect();
    let doc = Value::Obj(vec![
        ("root".into(), Value::Str(r.root.clone())),
        ("filesInspected".into(), Value::Num(r.files_inspected as f64)),
        ("maxHopsLimit".into(), Value::Num(r.max_hops_limit as f64)),
        ("pinballCount".into(), Value::Num(r.pinball_count as f64)),
        ("entries".into(), Value::Arr(entries)),
    ]);
    format!("{}\n", doc.to_json())
}
