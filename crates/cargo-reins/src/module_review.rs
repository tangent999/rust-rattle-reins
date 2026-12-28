//! Local review never changes the governed package set or issues a receipt.
use crate::{
    Options, ReinsConfig, WorkspaceInfo, audit,
    config::{cargo_command, normalize_rel_path},
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use syn::visit::{self, Visit};

fn sources(dir: &Path, paths: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if dir.is_symlink() {
        return Err(format!("Unsupported source link: {}", dir.display()));
    }
    if dir.is_dir() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if !matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some("target" | ".git")
            ) {
                sources(&path, paths)?;
            }
        }
    } else if dir.is_file() && dir.extension().is_some_and(|x| x == "rs") {
        paths.insert(dir.to_owned());
    }
    Ok(())
}

#[derive(Default)]
struct Names {
    exports: BTreeSet<String>,
    references: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Names {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if !matches!(node.vis, syn::Visibility::Inherited) {
            self.exports.insert(node.sig.ident.to_string());
        }
        visit::visit_item_fn(self, node);
    }
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if !matches!(node.vis, syn::Visibility::Inherited) {
            self.exports.insert(node.sig.ident.to_string());
        }
        visit::visit_impl_item_fn(self, node);
    }
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        self.references
            .extend(node.path.segments.iter().map(|p| p.ident.to_string()));
        visit::visit_expr_path(self, node);
    }
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        self.references.insert(node.method.to_string());
        visit::visit_expr_method_call(self, node);
    }
    fn visit_use_tree(&mut self, node: &'ast syn::UseTree) {
        match node {
            syn::UseTree::Path(p) => {
                self.references.insert(p.ident.to_string());
            }
            syn::UseTree::Name(n) => {
                self.references.insert(n.ident.to_string());
            }
            syn::UseTree::Rename(r) => {
                self.references.insert(r.ident.to_string());
            }
            _ => {}
        }
        visit::visit_use_tree(self, node);
    }
}

fn test(root: &Path, package: &str, filter: Option<&str>) -> Result<usize, String> {
    // --tests also includes unit targets, including packages with only a binary.
    let mut cmd = cargo_command(root);
    cmd.args([
        "test",
        "--package",
        package,
        if filter.is_some() {
            "--tests"
        } else {
            "--all-targets"
        },
    ]);
    if let Some(name) = filter {
        cmd.arg(name);
    }
    let out = cmd
        .args(["--", "--include-ignored"])
        .output()
        .map_err(|e| e.to_string())?;
    let log = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return Err(format!(
            "{package}: {log}\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let count = log
        .lines()
        .filter_map(|l| {
            l.strip_prefix("test result: ok. ")?
                .split_whitespace()
                .next()?
                .parse::<usize>()
                .ok()
        })
        .fold(0usize, usize::saturating_add);
    if count == 0 && filter.is_some() {
        return Err(format!("No tests matched {filter:?} in {package}"));
    }
    Ok(count)
}

pub(crate) fn run(ws: &WorkspaceInfo, opts: &Options) -> Result<(), String> {
    if !opts.packages.is_empty() || opts.force || (opts.command == "inspect" && opts.dry_run) {
        return Err("Do not combine --module with --package, --force or inspect --dry-run".into());
    }
    let raw = opts.module.as_ref().ok_or("inspect --module PATH")?;
    let target = raw.canonicalize().map_err(|e| e.to_string())?;
    let root = ws.root.canonicalize().map_err(|e| e.to_string())?;
    if raw.is_symlink() || !target.starts_with(&root) {
        return Err("Select a source path in this workspace".into());
    }
    let mut files = BTreeSet::new();
    sources(&target, &mut files)?;
    if files.is_empty() {
        return Err("No Rust files selected".into());
    }
    let mut owners = BTreeSet::new();
    let mut all = Vec::new();
    for m in &ws.members {
        let mut paths = BTreeSet::new();
        for source in m.src_dirs.iter().chain(&m.extra_rs_files) {
            sources(&root.join(source), &mut paths)?;
        }
        if !paths.is_disjoint(&files) {
            owners.insert(m.name.as_str());
        }
        all.push((m.name.as_str(), paths));
    }
    let owner = owners
        .first()
        .filter(|_| owners.len() == 1)
        .ok_or("Select exactly one package source subtree")?;
    if !all
        .iter()
        .any(|(name, p)| name == owner && files.is_subset(p))
    {
        return Err("Selection extends beyond the owner source roots".into());
    }
    let cfg = ReinsConfig::load(ws)?;
    let relative = |p: &Path| normalize_rel_path(&root, p).ok_or("Source outside workspace");
    let mut selected = Names::default();
    let mut names = Vec::new();
    let mut issues = Vec::new();
    for p in &files {
        let rel = relative(p)?;
        let code = fs::read_to_string(p).map_err(|e| e.to_string())?;
        selected.visit_file(&syn::parse_file(&code).map_err(|e| format!("{rel}: {e}"))?);
        if opts.command == "inspect" {
            issues.extend(audit::audit_rust_source_with_options(
                &rel,
                &code,
                cfg.is_spec_rs_file(&rel),
                cfg.l3.forbid_trusted_in_non_spec,
                cfg.is_in_l3_member(ws, &rel),
            )?);
        }
        if let Some(base) = p
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !matches!(*s, "lib" | "main" | "mod"))
        {
            selected.exports.insert(base.to_owned());
        }
        names.push(rel);
    }
    let mut callers = Vec::new();
    let mut skipped = Vec::new();
    for (pkg, paths) in all {
        for path in paths.difference(&files) {
            let rel = relative(path)?;
            let Some(tree) = fs::read_to_string(path)
                .ok()
                .and_then(|s| syn::parse_file(&s).ok())
            else {
                skipped.push(rel);
                continue;
            };
            let mut visitor = Names::default();
            visitor.visit_file(&tree);
            let hits = visitor
                .references
                .intersection(&selected.exports)
                .collect::<Vec<_>>();
            if !hits.is_empty() {
                callers.push(json!({"package":pkg,"source":rel,"matches":hits}));
            }
        }
    }
    let mut tests = Vec::new();
    let mut failures = issues;
    if opts.command == "inspect" && failures.is_empty() {
        for pkg in &opts.callers {
            if pkg.as_str() == *owner || !ws.members.iter().any(|m| m.name == *pkg) {
                return Err(format!("Unknown caller package: {pkg}"));
            }
        }
        for pkg in std::iter::once(*owner).chain(opts.callers.iter().map(String::as_str)) {
            let filter = if pkg == *owner {
                opts.test_filter.as_deref()
            } else {
                None
            };
            match test(&ws.root, pkg, filter) {
                Ok(0) if pkg != *owner => failures.push(format!("No interface tests in {pkg}")),
                Ok(n) => tests.push(json!({"package":pkg,"passed":n,"filter":filter})),
                Err(e) => failures.push(e),
            }
        }
    }
    let limits=opts.tr("Candidate callers are name matches, not a complete call graph. Package lints, dependency checks, proofs and formal acceptance require package scope.",
        "调用方为名称匹配的候选，无法覆盖所有间接调用。编译限制、依赖检查、证明及正式验收仍需按包执行。");
    let next=opts.tr("Run inspect for local AST checks and owner tests. Add --test-filter NAME or --caller PACKAGE for interface tests. For L3+, extract a small crate only after approval, keep the old API and compare identical inputs before switching. Revert by restoring the original implementation.",
        "inspect 执行局部静态审计和所属包测试。用 --test-filter 名称 定向测试，--caller 包名 回归调用方。L3+ 需要批准后提取内核包，保留旧接口并对比相同输入。回退时恢复原实现。");
    if opts.json {
        println!(
            "{}",
            json!({"mode":opts.command,"owner":owner,"files":names,"caller_candidates":callers,"unparsed":skipped,"tests":tests,"errors":failures,"formal_acceptance":false,"limits":limits,"next":next})
        );
    } else {
        println!(
            "{} {owner}\n{}",
            opts.tr("Owner", "所属包"),
            names.join("\n")
        );
        println!(
            "{} {}",
            opts.tr("Candidate callers", "候选调用方"),
            json!(callers)
        );
        if !skipped.is_empty() {
            println!("{} {:?}", opts.tr("Not parsed", "未解析"), skipped);
        }
        for record in tests {
            println!("{} {record}", opts.tr("Tests", "测试"));
        }
        println!("{limits}\n{next}");
    }
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    Ok(())
}
