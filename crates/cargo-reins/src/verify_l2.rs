//! Phase 2 (Assurance Level L2) static Kani contract & proof-harness coverage
//! analyzer, harness inventory collector, and `cargo kani -Z function-contracts`
//! execution gate.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::TokenTree;
use syn::visit::{self, Visit};
use syn::{Attribute, ImplItemFn, ItemFn, ItemImpl, ItemMod, Meta, Type, Visibility};

use crate::audit::{
    collect_rs_files, extract_leading_path_last_ident, has_positive_cfg_gate,
    split_top_level_commas,
};
use crate::config::{MemberInfo, ReinsConfig, WorkspaceInfo, cargo_command, normalize_rel_path};

#[derive(Debug, Clone)]
struct PubFnRecord {
    file: String,
    line: usize,
    /// Display name: `fn_name` for free functions, `TypeName::method` for inherent methods.
    display_name: String,
    /// Bare function/method identifier.
    bare_name: String,
    /// Type name for inherent `impl` methods (e.g. `FrameBuilder`).
    owner_type: Option<String>,
    /// Whether the function carries a `requires` / `ensures` / `modifies` contract attribute.
    has_contract: bool,
    clauses: String,
}

#[derive(Debug, Clone)]
struct KaniHarnessRecord {
    crate_name: String,
    harness_name: String,
    /// `Some(target)` for `#[kani::proof_for_contract(target)]`, `None` for `#[kani::proof]`.
    contract_target: Option<String>,
    domain: String,
}

impl KaniHarnessRecord {
    fn lock_entry(&self) -> String {
        match &self.contract_target {
            Some(target) => format!(
                "{}::proof_for_contract::{}::{}",
                self.crate_name, target, self.harness_name
            ),
            None => format!("{}::proof::{}", self.crate_name, self.harness_name),
        }
    }
}

fn contract_text(sig: &syn::Signature, attrs: &[Attribute]) -> String {
    let clauses = attrs.iter().filter(|a| {
        a.path().segments.last().is_some_and(|s| {
            matches!(
                s.ident.to_string().as_str(),
                "requires" | "ensures" | "modifies" | "cfg_attr" | "cfg"
            )
        })
    });
    quote::quote!(#sig #(#clauses)*).to_string()
}

struct PubFnCollector<'a> {
    rel_path: &'a str,
    current_impl_type: Option<String>,
    skip_depth: usize,
    pub_fns: Vec<PubFnRecord>,
}

impl<'ast> Visit<'ast> for PubFnCollector<'_> {
    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        let is_test_or_kani = has_positive_cfg_gate(&node.attrs, &["test", "kani"]);
        if is_test_or_kani {
            self.skip_depth = self.skip_depth.saturating_add(1);
            visit::visit_item_mod(self, node);
            self.skip_depth = self.skip_depth.saturating_sub(1);
        } else {
            visit::visit_item_mod(self, node);
        }
    }

    fn visit_item_impl(&mut self, node: &'ast ItemImpl) {
        if self.skip_depth > 0 || has_positive_cfg_gate(&node.attrs, &["test", "kani"]) {
            return;
        }
        // Only inherent `impl` blocks define public inherent methods (trait impls have
        // `node.trait_.is_some()` and inherit trait visibility).
        if node.trait_.is_some() {
            return;
        }
        let prev = self.current_impl_type.take();
        self.current_impl_type = extract_type_base_ident(&node.self_ty);
        visit::visit_item_impl(self, node);
        self.current_impl_type = prev;
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        if self.skip_depth > 0 || has_positive_cfg_gate(&node.attrs, &["test", "kani"]) {
            return;
        }
        if matches!(node.vis, Visibility::Public(_)) {
            let name = node.sig.ident.to_string();
            let line = node.sig.fn_token.span.start().line;
            self.pub_fns.push(PubFnRecord {
                file: String::from(self.rel_path),
                line,
                display_name: name.clone(),
                bare_name: name,
                owner_type: None,
                has_contract: has_contract_attribute(&node.attrs),
                clauses: contract_text(&node.sig, &node.attrs),
            });
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if self.skip_depth > 0 || has_positive_cfg_gate(&node.attrs, &["test", "kani"]) {
            return;
        }
        if matches!(node.vis, Visibility::Public(_)) {
            let bare_name = node.sig.ident.to_string();
            let line = node.sig.fn_token.span.start().line;
            let display_name = match &self.current_impl_type {
                Some(ty) => format!("{ty}::{bare_name}"),
                None => bare_name.clone(),
            };
            self.pub_fns.push(PubFnRecord {
                file: String::from(self.rel_path),
                line,
                display_name,
                bare_name,
                owner_type: self.current_impl_type.clone(),
                has_contract: has_contract_attribute(&node.attrs),
                clauses: contract_text(&node.sig, &node.attrs),
            });
        }
    }
}

struct KaniHarnessCollector<'a> {
    crate_name: &'a str,
    harnesses: Vec<KaniHarnessRecord>,
}

impl KaniHarnessCollector<'_> {
    fn inspect_fn(&mut self, name: &str, attrs: &[Attribute], body: &syn::Block) {
        for attr in attrs {
            if let Some(target_opt) = parse_kani_harness_attr(attr) {
                self.harnesses.push(KaniHarnessRecord {
                    crate_name: String::from(self.crate_name),
                    harness_name: String::from(name),
                    contract_target: target_opt,
                    domain: quote::quote!(#(#attrs)* #body).to_string(),
                });
            }
        }
    }
}

impl<'ast> Visit<'ast> for KaniHarnessCollector<'_> {
    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        let name = node.sig.ident.to_string();
        self.inspect_fn(&name, &node.attrs, &node.block);
        visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        let name = node.sig.ident.to_string();
        self.inspect_fn(&name, &node.attrs, &node.block);
        visit::visit_impl_item_fn(self, node);
    }
}

fn extract_type_base_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

// Static quality floor, not a theorem about the business semantics.
fn has_contract_attribute(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr
            .path()
            .segments
            .last()
            .is_some_and(|s| s.ident == "ensures")
        {
            return false;
        }
        let Ok(closure) = attr.parse_args::<syn::ExprClosure>() else {
            return false;
        };
        meaningful(&closure.body)
    })
}
fn meaningful(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::Lit(_) => false,
        syn::Expr::Paren(p) => meaningful(&p.expr),
        syn::Expr::Group(p) => meaningful(&p.expr),
        syn::Expr::Block(b) => match b.block.stmts.last() {
            Some(syn::Stmt::Expr(value, None)) => meaningful(value),
            _ => false,
        },
        syn::Expr::Binary(b) if matches!(b.op, syn::BinOp::Eq(_)) => {
            !matches!((&*b.left,&*b.right),(syn::Expr::Path(x),syn::Expr::Path(y)) if x.path.get_ident().is_some() && x.path.get_ident()==y.path.get_ident())
        }
        _ => true,
    }
}

/// Parses a `#[kani::proof]`, `#[kani::proof_for_contract(target)]`, or
/// `#[cfg_attr(kani, kani::proof...)]` attribute.
///
/// Returns `Some(Some(target))` for `proof_for_contract`, `Some(None)` for `proof`,
/// and `None` for unrelated attributes.
fn parse_kani_harness_attr(attr: &Attribute) -> Option<Option<String>> {
    let segs: Vec<String> = attr
        .path()
        .segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect();

    if segs.iter().any(|s| s == "kani")
        && let Some(last) = segs.last()
    {
        if last == "proof" {
            return Some(None);
        }
        if last == "proof_for_contract"
            && let Meta::List(ref list) = attr.meta
        {
            let target = compact_path_tokens(list.tokens.clone());
            if !target.is_empty() {
                return Some(Some(target));
            }
        }
    }

    if attr.path().is_ident("cfg_attr")
        && let Meta::List(ref list) = attr.meta
    {
        let tokens: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
        let parts = split_top_level_commas(&tokens);
        if let Some((_, nested)) = parts.split_first() {
            for item in nested {
                if let Some((id, rest)) = extract_leading_path_last_ident(item) {
                    if id == "proof" {
                        return Some(None);
                    }
                    if id == "proof_for_contract"
                        && let Some(TokenTree::Group(g)) = rest.first()
                    {
                        let target = compact_path_tokens(g.stream());
                        if !target.is_empty() {
                            return Some(Some(target));
                        }
                    }
                }
            }
        }
    }

    None
}

fn compact_path_tokens(stream: proc_macro2::TokenStream) -> String {
    stream
        .to_string()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Checks whether a `#[kani::proof_for_contract(target)]` target path binds a
/// given `pub fn` (handling module prefixes and turbofish type arguments such as
/// `FrameBuilder::<Sealed>::as_bytes` or `crate::fast_codec::encode_fast`).
fn target_matches_pub_fn(target: &str, pf: &PubFnRecord) -> bool {
    let normalized = strip_generic_args(target);
    let segments: Vec<&str> = normalized.split("::").filter(|s| !s.is_empty()).collect();

    let Some(&last) = segments.last() else {
        return false;
    };
    if last != pf.bare_name {
        return false;
    }

    match &pf.owner_type {
        Some(owner) => {
            if segments.len() >= 2
                && let Some(&penultimate) = segments.get(segments.len().saturating_sub(2))
            {
                penultimate == owner
            } else {
                false
            }
        }
        None => true,
    }
}

/// Strips `<...>` generic arguments from a compacted path string
/// (e.g. `FrameBuilder::<Sealed>::seal` -> `FrameBuilder::seal`).
fn strip_generic_args(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut depth: usize = 0;
    for ch in path.chars() {
        match ch {
            '<' => depth = depth.saturating_add(1),
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.replace("::::", "::")
}

fn collect_member_rs_files(
    root: &Path,
    member: &MemberInfo,
    include_tests: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let Some(member_dir) = member.manifest_path.parent() else {
        return Ok(files);
    };

    collect_rs_files(&member_dir.join("src"), &mut files)?;
    if include_tests {
        collect_rs_files(&member_dir.join("tests"), &mut files)?;
    }
    for extra in &member.extra_rs_files {
        let full = root.join(extra);
        if full.is_file() {
            files.push(full);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_member_kani_harnesses(
    root: &Path,
    member: &MemberInfo,
) -> Result<Vec<KaniHarnessRecord>, String> {
    let files = collect_member_rs_files(root, member, true)?;
    let mut collector = KaniHarnessCollector {
        crate_name: &member.name,
        harnesses: Vec::new(),
    };

    for path in &files {
        let content = fs::read_to_string(path)
            .map_err(|err| format!("Failed to read `{}`: {err}", path.display()))?;
        let syntax = syn::parse_file(&content).map_err(|err| {
            format!(
                "Failed to parse `{}` for Kani harness discovery: {err}",
                path.display()
            )
        })?;
        collector.visit_file(&syntax);
    }

    Ok(collector.harnesses)
}

/// Collects a sorted, deterministic list of all Kani proof harnesses across the
/// workspace for `reins.lock` (`[kani]`).
pub(crate) fn collect_kani_harnesses(ws: &WorkspaceInfo) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    for member in &ws.members {
        let records = collect_member_kani_harnesses(&ws.root, member)?;
        for rec in records {
            entries.push(rec.lock_entry());
        }
    }
    entries.sort();
    Ok(entries)
}

fn interfaces(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
    member: &MemberInfo,
) -> Result<Vec<PubFnRecord>, String> {
    let src_files = collect_member_rs_files(&ws.root, member, false)?;
    let mut pub_fns = Vec::new();

    for path in &src_files {
        let rel = normalize_rel_path(&ws.root, path).unwrap_or_else(|| path.display().to_string());
        if cfg.is_spec_rs_file(&rel) {
            continue;
        }
        let content = fs::read_to_string(path)
            .map_err(|err| format!("Failed to read `{}`: {err}", path.display()))?;
        let syntax = syn::parse_file(&content).map_err(|err| {
            format!(
                "Failed to parse `{}` for L2 contract audit: {err}",
                path.display()
            )
        })?;
        let mut collector = PubFnCollector {
            rel_path: &rel,
            current_impl_type: None,
            skip_depth: 0,
            pub_fns: Vec::new(),
        };
        collector.visit_file(&syntax);
        pub_fns.extend(collector.pub_fns);
    }

    Ok(pub_fns)
}

pub(crate) fn contracts(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
) -> Result<Vec<crate::specification::Contract>, String> {
    let mut out = Vec::new();
    for member in cfg.crates_for_l2_kani(ws) {
        let interfaces = interfaces(ws, cfg, member)?;
        for h in collect_member_kani_harnesses(&ws.root, member)? {
            let Some(target) = &h.contract_target else {
                continue;
            };
            for f in interfaces
                .iter()
                .filter(|f| target_matches_pub_fn(target, f))
            {
                out.push(crate::specification::Contract::new(
                    h.lock_entry(),
                    &f.clauses,
                    &h.domain,
                ));
            }
        }
    }
    Ok(out)
}

/// Runs the static L2 contract & `#[kani::proof_for_contract]` coverage audit
/// across all workspace members declared as `L2` or higher in `.reins.toml`.
///
/// Runs cleanly on ALL platforms (Windows, macOS, Linux) with zero external tools.
pub(crate) fn run_l2_contract_coverage_audit(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
) -> Result<(), String> {
    let l2_members = cfg.crates_for_l2_kani(ws);
    if l2_members.is_empty() {
        return Ok(());
    }

    println!(
        "[reins L2] Auditing Kani function-contract & harness coverage ({} L2+ crate(s))...",
        l2_members.len()
    );

    let mut failures = Vec::new();

    for member in &l2_members {
        let pub_fns = interfaces(ws, cfg, member)?;
        let harnesses = collect_member_kani_harnesses(&ws.root, member)?;
        let contract_targets: Vec<&str> = harnesses
            .iter()
            .filter_map(|h| h.contract_target.as_deref())
            .collect();

        let total = pub_fns.len();
        if total == 0 {
            println!(
                "  OK ({} [{}]: 0 non-spec `pub fn` items)",
                member.name,
                cfg.level_for(&member.name)
            );
            continue;
        }

        let mut covered: usize = 0;
        let mut missing_details = Vec::new();

        for pf in &pub_fns {
            let has_harness = contract_targets
                .iter()
                .any(|t| target_matches_pub_fn(t, pf));
            let contract_ok = !cfg.l2.require_pub_fn_contracts || pf.has_contract;

            if has_harness && contract_ok {
                covered = covered.saturating_add(1);
            } else {
                let mut reasons = Vec::new();
                if !contract_ok {
                    reasons.push("missing nontrivial #[reins::ensures] result or state contract");
                }
                if !has_harness {
                    reasons.push("missing `#[kani::proof_for_contract(...)]` harness");
                }
                missing_details.push(format!(
                    "  - {}:{} (`{}` in `{}`): {}",
                    pf.file,
                    pf.line,
                    pf.display_name,
                    member.name,
                    reasons.join(" + ")
                ));
            }
        }

        let covered_u32 = u32::try_from(covered).unwrap_or(u32::MAX);
        let total_u32 = u32::try_from(total).unwrap_or(u32::MAX);
        let pct = if total_u32 > 0 {
            (f64::from(covered_u32) / f64::from(total_u32)) * 100.0
        } else {
            100.0
        };

        if pct < cfg.l2.min_contract_coverage || !missing_details.is_empty() {
            failures.push(format!(
                "Crate `{}` [{}]: contract/proof coverage {:.1}% ({covered}/{total}, required >= {:.1}%):\n{}",
                member.name,
                cfg.level_for(&member.name),
                pct,
                cfg.l2.min_contract_coverage,
                missing_details.join("\n")
            ));
        } else {
            let unique_harnesses: BTreeSet<&str> =
                harnesses.iter().map(|h| h.harness_name.as_str()).collect();
            println!(
                "  OK ({} [{}]: {covered}/{total} `pub fn` contract + harness present (static only) [{:.1}% >= {:.1}%], {} Kani harness(es))",
                member.name,
                cfg.level_for(&member.name),
                pct,
                cfg.l2.min_contract_coverage,
                unique_harnesses.len()
            );
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "L2 Kani function-contract coverage gate FAILED (P2-C):\n{}",
            failures.join("\n")
        ));
    }

    Ok(())
}

/// Runs `cargo kani -Z function-contracts` on all `L2+` crates (or fallback to
/// workspace/reins-demo when no L2 crate is declared).
pub(crate) fn run_kani_verification(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    println!("[reins L2] Running Kani formal verifier (`cargo kani -Z function-contracts`)...");
    let check = cargo_command(&ws.root).args(["kani", "--version"]).output();

    let Ok(out) = check else {
        return Err(String::from(
            "Kani requested, but `cargo kani` could not be invoked.\n\
             Note: Kani officially supports Linux, macOS, and Windows WSL2.\n\
             Install with: cargo install --locked kani-verifier && cargo kani setup",
        ));
    };
    if !out.status.success() {
        return Err(String::from(
            "Kani requested, but `cargo kani` is not installed.\n\
             Note: Kani officially supports Linux, macOS, and Windows WSL2.\n\
             Install with: cargo install --locked kani-verifier && cargo kani setup",
        ));
    }

    let l2_members = cfg.crates_for_l2_kani(ws);
    let target_packages: Vec<String> = if !l2_members.is_empty() {
        l2_members.iter().map(|m| m.name.clone()).collect()
    } else if ws.root.join("crates/reins-demo").is_dir() {
        vec![String::from("reins-demo")]
    } else {
        Vec::new()
    };

    if target_packages.is_empty() {
        let status = cargo_command(&ws.root)
            .args([
                "kani",
                "-Z",
                "function-contracts",
                "-Z",
                "stubbing",
                "-Z",
                "unstable-options",
                "--output-format",
                "terse",
                "-j",
                "4",
                "--tests",
                "--cbmc-args",
                "--object-bits",
                "11",
            ])
            .status()
            .map_err(|err| format!("Failed to execute `cargo kani`: {err}"))?;
        if !status.success() {
            return Err(format!(
                "`cargo kani -Z function-contracts -Z stubbing -j 4 --tests` failed with {status}"
            ));
        }
        return Ok(());
    }

    for pkg in &target_packages {
        println!(
            "  Verifying `{pkg}` with `cargo kani -Z function-contracts -Z stubbing -j 4 --package {pkg} --tests --cbmc-args --object-bits 11`..."
        );
        let output = cargo_command(&ws.root)
            .args([
                "kani",
                "-Z",
                "function-contracts",
                "-Z",
                "stubbing",
                "-Z",
                "unstable-options",
                "--output-format",
                "terse",
                "-j",
                "4",
                "--package",
                pkg,
                "--tests",
                "--cbmc-args",
                "--object-bits",
                "11",
            ])
            .output()
            .map_err(|err| format!("Failed to execute `cargo kani` for `{pkg}`: {err}"))?;
        let status = output.status;
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        println!("{log}");
        if status.success() {
            let count = crate::acceptance::proof_count("kani", &log).unwrap_or_default();
            let expected = collect_kani_harnesses(ws)?
                .into_iter()
                .filter(|s| s.starts_with(&format!("{pkg}::")))
                .count();
            if count == 0 || count < expected {
                return Err(format!(
                    "incomplete {pkg}: got {count} verified Kani harnesses, inventory {expected}"
                ));
            }
            println!("  OK (Kani package {pkg}: {count} verified)");
        }
        if !status.success() {
            return Err(format!(
                "Kani formal verification failed for `{pkg}` with exit status {status}"
            ));
        }
    }

    println!(
        "  OK (Kani function-contract proofs passed for {} crate(s))",
        target_packages.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_fingerprint_includes_requires_but_not_the_implementation() {
        fn signature(code: &str) -> String {
            let node = syn::parse_str::<ItemFn>(code).expect("valid item");
            contract_text(&node.sig, &node.attrs)
        }
        let code = "#[reins::requires(n > 0)] pub fn f(n:u32)->u32{n}";
        assert_ne!(signature(code), signature(&code.replace("> 0", "> 3")));
        assert_eq!(
            signature(code),
            signature(&code.replace("{n}", "{n.saturating_add(1)}"))
        );
    }

    #[test]
    fn matches_free_and_inherent_method_targets_with_generics() {
        let free_fn = PubFnRecord {
            file: String::from("src/fast.rs"),
            line: 10,
            display_name: String::from("encode_fast"),
            bare_name: String::from("encode_fast"),
            owner_type: None,
            has_contract: true,
            clauses: String::new(),
        };
        assert!(target_matches_pub_fn("encode_fast", &free_fn));
        assert!(target_matches_pub_fn(
            "crate::fast_codec::encode_fast",
            &free_fn
        ));
        assert!(!target_matches_pub_fn("decode_fast", &free_fn));

        let method = PubFnRecord {
            file: String::from("src/typestate.rs"),
            line: 42,
            display_name: String::from("FrameBuilder::seal"),
            bare_name: String::from("seal"),
            owner_type: Some(String::from("FrameBuilder")),
            has_contract: true,
            clauses: String::new(),
        };
        assert!(target_matches_pub_fn("FrameBuilder::seal", &method));
        assert!(target_matches_pub_fn("FrameBuilder::<Open>::seal", &method));
        assert!(target_matches_pub_fn(
            "reins_demo::typestate::FrameBuilder::<Open>::seal",
            &method
        ));
        assert!(!target_matches_pub_fn("OtherType::seal", &method));
        assert!(!target_matches_pub_fn("seal", &method));
    }

    #[test]
    fn fails_closed_when_l2_pub_fn_lacks_contract_or_harness() {
        let tmp = crate::config::create_test_temp_dir("reins-l2-test");
        let src_dir = tmp.join("src");
        fs::create_dir_all(&src_dir).expect("create src");
        fs::write(
            src_dir.join("lib.rs"),
            r#"
            #[reins::ensures(|r| *r > 0)]
            pub fn proved_fn() -> usize { 1 }

            pub fn unproved_fn() -> usize { 2 }

            #[cfg(not(test))]
            pub mod sneaky_not_test {
                pub fn hidden_prod_fn() -> usize { 3 }
            }

            #[cfg(kani)]
            mod kani_proofs {
                #[kani::proof_for_contract(proved_fn)]
                fn verify_proved() {
                    let _: usize = super::proved_fn();
                }
            }
            "#,
        )
        .expect("write lib.rs");

        let ws = WorkspaceInfo {
            root: tmp.clone(),
            is_workspace: false,
            members: vec![MemberInfo {
                name: String::from("pilot"),
                manifest_path: tmp.join("Cargo.toml"),
                rel_manifest_path: String::from("Cargo.toml"),
                member_rel_dir: String::new(),
                is_untested_proc_macro: false,
                depends_on_proved_ops: false,
                src_dirs: vec![String::from("src")],
                extra_rs_files: vec![],
            }],
        };

        fs::write(tmp.join(".reins.toml"), "[levels]\npilot = \"L2\"\n").expect("write cfg");
        let cfg = ReinsConfig::load(&ws).expect("load cfg");

        let err = run_l2_contract_coverage_audit(&ws, &cfg)
            .expect_err("unproved pub fn in L2 crate must fail");
        assert!(err.contains("unproved_fn"));
        assert!(err.contains("hidden_prod_fn"));
        assert!(err.contains("33.3%"));

        fs::remove_dir_all(&tmp).expect("cleanup");
    }
}

#[test]
fn contract_requires_a_meaningful_postcondition() {
    for predicate in [
        "requires(true)",
        "ensures(|_| true)",
        "ensures(|r| { true })",
        "ensures(|r| r == r)",
    ] {
        let sample =
            syn::parse_str::<syn::ItemFn>(&format!("#[reins::{predicate}] pub fn sample() {{}}"))
                .expect("valid sample");
        assert!(!has_contract_attribute(&sample.attrs));
    }
}
