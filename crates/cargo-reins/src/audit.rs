//! AST-based anti-cheating source auditor powered by `syn` + `proc-macro2`.
//!
//! Phase 1 (L0) guarantees:
//! - Properly ignores `//` and nested `/* ... */` comments, raw strings `r#"..."#`,
//!   and character literals like `'"'`.
//! - Inspects every crate-level (`#![...]`) and item/stmt/expr (`#[...]`) attribute,
//!   including nested `#[cfg_attr(..., allow/expect/ignore)]`.
//! - Flags statically always-false `#[cfg(...)]` predicates (`any()`, `false`,
//!   `not(all())`, `not(true)`, `all(..., any())`) used to hide failing tests (E2).
//! - Inspects macro invocations (`todo!`, `unimplemented!`, `dbg!`) and recursively
//!   scans macro token streams so forbidden attributes/macros cannot be smuggled
//!   inside `macro_rules!`.
//!
//! Phase 2 (L1/L2) adversarial anti-cheating guarantees:
//! - **P2-A (Verification-time code divergence)**: Blocks `#[cfg(kani)]` /
//!   `#[cfg(not(kani))]` inside non-proof `src/` functions or items, preventing an
//!   AI from substituting a fake oracle path only during Kani verification.
//!   Allowed ONLY in `tests/`, `#[cfg(test)]` modules, dedicated `#[cfg(kani)] mod`
//!   proof modules, functions marked `#[kani::proof]` / `#[kani::proof_for_contract]`,
//!   or the protected `reins-contracts` macro definition crate itself.
//! - **P2-B (Vacuous Kani proofs)**: Blocks `kani::assume(...)` outside Kani proof
//!   harnesses, blocks `kani::assume(false)` everywhere, and blocks
//!   `#[kani::should_panic]` on proof harnesses.
//! - **P2-D (Out-of-tree module smuggling)**: Blocks `#[path = "..."]` pointing to
//!   parent (`..`) or absolute paths outside audited `scan_dirs`.
//!
//! Phase 3 (L3 / Verus) adversarial anti-cheating guarantees:
//! - **P3-A (Verus-only code divergence)**: Blocks `#[cfg(verus_only)]` /
//!   `#[cfg(not(verus_only))]` everywhere in governed `src/` EXCEPT on `use`
//!   imports and allow-listed non-cheating verifier config attributes; blocks
//!   `#[cfg(verus_keep_ghost*)]` / `#[cfg(verus_verify_core)]` unconditionally.
//! - **P3-B (Proof holes, unchecked axioms & `#[verus::trusted]` smuggling)**:
//!   Inside `verus! { ... }` and governed non-`spec_*` `src/`, blocks
//!   `assume(...)`, `admit()`, `axiom fn`, `assume_specification`,
//!   `#[verifier::external_body]`, `#[verifier::external]`,
//!   `#[verifier::external_fn_specification]`, `#[verifier::assume_*]`,
//!   `#[verifier::exec_allows_no_decreases_clause]`, and `#[verus::trusted]`
//!   (which would otherwise carve out holes under Verus `--no-cheating`).

use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{
    Attribute, Block, Expr, ExprCall, ExprPath, ImplItemFn, Item, ItemFn, ItemMod, ItemUse, Lit,
    Macro, Meta, Stmt, UseTree,
};

use crate::config::{ReinsConfig, WorkspaceInfo, normalize_rel_path, normalize_slashes};

pub(crate) fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("Failed to read directory `{}`: {err}", dir.display()))?;
    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("Failed to read entry in `{}`: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && (name == "target" || name == ".git")
            {
                continue;
            }
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Runs the AST-based anti-cheating source audit across all governed Rust files.
pub(crate) fn run_source_audit(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    let root = &ws.root;
    println!(
        "[reins 1/6] Auditing governed Rust AST ({}) for L0/L2/L3 bypass attempts...",
        cfg.scan_dirs.join(", ")
    );

    let mut rs_files = Vec::new();
    for rel_dir in &cfg.scan_dirs {
        collect_rs_files(&root.join(rel_dir), &mut rs_files)?;
    }
    for rel_file in &cfg.extra_rs_files {
        let full = root.join(rel_file);
        if full.is_file() {
            rs_files.push(full);
        }
    }
    rs_files.sort();
    rs_files.dedup();

    let mut violations = Vec::new();

    for path in &rs_files {
        let content = fs::read_to_string(path)
            .map_err(|err| format!("Failed to read `{}`: {err}", path.display()))?;
        let rel = normalize_rel_path(root, path).unwrap_or_else(|| path.display().to_string());
        let is_spec_file = cfg.is_spec_rs_file(&rel);
        let in_l3_member = cfg.is_in_l3_member(ws, &rel);
        let file_violations = audit_rust_source_with_options(
            &rel,
            &content,
            is_spec_file,
            cfg.l3.forbid_trusted_in_non_spec,
            in_l3_member,
        )?;
        violations.extend(file_violations);
    }

    if !violations.is_empty() {
        return Err(format!(
            "AST anti-cheating source audit FAILED ({} violation(s)):\n{}",
            violations.len(),
            violations.join("\n")
        ));
    }

    println!(
        "  OK ({} Rust file(s) AST-audited, 0 bypass attempts)",
        rs_files.len()
    );
    Ok(())
}

/// Parses and audits a single Rust source file, returning all violations found.
/// Fail-closed if the file is not valid Rust syntax.
#[cfg(test)]
pub(crate) fn audit_rust_source(rel_path: &str, content: &str) -> Result<Vec<String>, String> {
    let norm = normalize_slashes(rel_path);
    let is_spec_file = Path::new(&norm)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|f| f.starts_with("spec_") && f.ends_with(".rs"));
    let in_l3_member = norm.contains("/kernel/") || norm.starts_with("crates/reins-verus-kernel/");
    audit_rust_source_with_options(rel_path, content, is_spec_file, true, in_l3_member)
}

/// Parses and audits a single Rust source file with explicit spec/L3 context.
pub(crate) fn audit_rust_source_with_options(
    rel_path: &str,
    content: &str,
    is_spec_file: bool,
    forbid_trusted_in_non_spec: bool,
    in_l3_member: bool,
) -> Result<Vec<String>, String> {
    let syntax_tree = syn::parse_file(content).map_err(|err| {
        format!("Failed to parse `{rel_path}` as valid Rust (fail-closed): {err}")
    })?;

    let norm = normalize_slashes(rel_path);
    let in_test_file = is_test_or_harness_file(&norm);
    let in_contracts_crate = norm.starts_with("crates/reins-contracts/")
        || norm.starts_with("crates/reins-contracts-macros/");
    let in_proved_ops_tcb_crate = norm.starts_with("crates/reins-proved-ops/");

    let mut visitor = AuditVisitor {
        rel_path,
        in_test_file,
        in_contracts_crate,
        in_proved_ops_tcb_crate,
        in_l3_member,
        is_spec_file,
        forbid_trusted_in_non_spec,
        in_test_or_kani_mod_depth: 0,
        in_kani_harness_fn_depth: 0,
        in_test_fn_depth: 0,
        allow_cfg_kani_on_current_item: false,
        allow_cfg_verus_only_on_current_item: false,
        violations: Vec::new(),
    };
    visitor.visit_file(&syntax_tree);
    Ok(visitor.violations)
}

fn is_test_or_harness_file(norm_path: &str) -> bool {
    norm_path.starts_with("tests/")
        || norm_path.contains("/tests/")
        || norm_path.starts_with("benches/")
        || norm_path.contains("/benches/")
        || norm_path.starts_with("examples/")
        || norm_path.contains("/examples/")
}

struct AuditVisitor<'a> {
    rel_path: &'a str,
    in_test_file: bool,
    in_contracts_crate: bool,
    in_proved_ops_tcb_crate: bool,
    in_l3_member: bool,
    is_spec_file: bool,
    forbid_trusted_in_non_spec: bool,
    in_test_or_kani_mod_depth: usize,
    in_kani_harness_fn_depth: usize,
    in_test_fn_depth: usize,
    allow_cfg_kani_on_current_item: bool,
    allow_cfg_verus_only_on_current_item: bool,
    violations: Vec<String>,
}

impl AuditVisitor<'_> {
    fn in_kani_allowed_context(&self) -> bool {
        self.in_test_file
            || self.in_contracts_crate
            || self.in_test_or_kani_mod_depth > 0
            || self.in_kani_harness_fn_depth > 0
    }

    fn in_verus_governed_src(&self) -> bool {
        !self.in_test_file && !self.in_contracts_crate && self.in_test_or_kani_mod_depth == 0
    }

    fn check_proved_ops_use_tree(&mut self, tree: &UseTree, line: usize) {
        match tree {
            UseTree::Path(p) => {
                if p.ident == "reins_proved_ops"
                    && !self.in_l3_member
                    && !self.in_proved_ops_tcb_crate
                    && self.in_verus_governed_src()
                {
                    self.push_violation(
                        line,
                        "forbidden `use reins_proved_ops::...` in non-L3 crate (P3-G) -> \
                         Proved zero-check primitives may ONLY be used inside `L3` Verus-verified crates.",
                    );
                }
                self.check_proved_ops_use_tree(&p.tree, line);
            }
            UseTree::Name(n) => {
                if n.ident == "reins_proved_ops"
                    && !self.in_l3_member
                    && !self.in_proved_ops_tcb_crate
                    && self.in_verus_governed_src()
                {
                    self.push_violation(
                        line,
                        "forbidden `use reins_proved_ops` in non-L3 crate (P3-G) -> \
                         Proved zero-check primitives may ONLY be used inside `L3` Verus-verified crates.",
                    );
                }
            }
            UseTree::Rename(r) => {
                if r.ident == "reins_proved_ops"
                    && !self.in_l3_member
                    && !self.in_proved_ops_tcb_crate
                    && self.in_verus_governed_src()
                {
                    self.push_violation(
                        line,
                        "forbidden renamed import of `reins_proved_ops` in non-L3 crate (P3-G).",
                    );
                }
                if (r.ident == "verus" || r.ident == "verus_")
                    && r.rename != r.ident
                    && self.in_verus_governed_src()
                {
                    self.push_violation(
                        line,
                        "forbidden renaming of `verus!` macro (`use ...::verus as ...`) in governed `src/` (P3-C) -> \
                         Invoke `verus! { ... }` directly so static L3 coverage and anti-cheating audits remain sound.",
                    );
                }
            }
            UseTree::Group(g) => {
                for item in &g.items {
                    self.check_proved_ops_use_tree(item, line);
                }
            }
            UseTree::Glob(_) => {}
        }
    }

    fn check_verus_forbidden_attr(
        &mut self,
        line: usize,
        ident: &str,
        tokens: &[TokenTree],
        context: &str,
    ) {
        if !self.in_verus_governed_src() {
            return;
        }
        match ident {
            "external_body" if self.in_proved_ops_tcb_crate => {}
            "external_body"
            | "external_fn_specification"
            | "external_trait_specification"
            | "assume_termination"
            | "assume_external_impl"
            | "assume_compatibility_with_trait_spec"
            | "assume_unsupported_attributes"
            | "exec_allows_no_decreases_clause" => {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden Verus escape hatch `#[verifier::{ident}]`{context} (P3-B) -> \
                         Prove the implementation instead of introducing unchecked verification holes."
                    ),
                );
            }
            "external" if path_contains_ident(tokens, "verifier") => {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[verifier::external]`{context} (P3-B) -> \
                         Do not exempt governed L3 items from Verus verification."
                    ),
                );
            }
            "trusted"
                if self.forbid_trusted_in_non_spec
                    && !self.is_spec_file
                    && !self.in_proved_ops_tcb_crate =>
            {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[...trusted]` attribute{context} in non-spec `src/` (P3-B) -> \
                         `#[verus::trusted]` (or imported `#[trusted]`) bypasses Verus `--no-cheating` and is disallowed in governed implementations."
                    ),
                );
            }
            _ => {}
        }
    }

    fn check_verus_cfg_predicate(
        &mut self,
        line: usize,
        inner: &[TokenTree],
        context: &str,
        allow_verus_only_use: bool,
    ) {
        if !self.in_verus_governed_src() {
            return;
        }
        for forbidden_cfg in [
            "verus_keep_ghost",
            "verus_keep_ghost_body",
            "verus_verify_core",
        ] {
            if predicate_mentions_ident(inner, forbidden_cfg) {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[cfg(...{forbidden_cfg}...)]` in governed `src/`{context} (P3-A) -> \
                         Do not branch executable code on internal Verus ghost flags."
                    ),
                );
            }
        }
        if predicate_mentions_ident(inner, "verus_only") && !allow_verus_only_use {
            self.push_violation(
                line,
                &format!(
                    "forbidden `#[cfg(...verus_only...)]` on non-`use` item in governed `src/`{context} (P3-A) -> \
                     `#[cfg(verus_only)]` is permitted ONLY on ghost `use` imports to prevent verification-vs-runtime divergence."
                ),
            );
        }
    }

    fn push_violation(&mut self, line: usize, detail: &str) {
        self.violations
            .push(format!("  - {}:{}: {detail}", self.rel_path, line));
    }

    fn check_path_attr(&mut self, line: usize, attr: &Attribute) {
        if let Meta::NameValue(ref nv) = attr.meta
            && let Expr::Lit(ref expr_lit) = nv.value
            && let Lit::Str(ref lit_str) = expr_lit.lit
        {
            let val = lit_str.value();
            let norm = val.replace('\\', "/");
            let is_abs = Path::new(&val).is_absolute() || norm.starts_with('/');
            let escapes = norm.split('/').any(|seg| seg == "..");
            if is_abs || escapes {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[path = \"{val}\"]` escaping module tree (P2-D) -> Keep all modules inside audited workspace directories."
                    ),
                );
            }
        }
    }

    fn inspect_attr_tokens(
        &mut self,
        line: usize,
        tokens: &[TokenTree],
        via_cfg_attr: bool,
        allow_verus_only_use: bool,
    ) {
        let Some((ident, rest)) = extract_leading_path_last_ident(tokens) else {
            return;
        };

        let context = if via_cfg_attr {
            " (inside `cfg_attr`)"
        } else {
            ""
        };

        self.check_verus_forbidden_attr(line, ident.as_str(), tokens, context);

        match ident.as_str() {
            "allow" => {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[allow(...)]` attribute{context} -> Fix the underlying issue instead of silencing lints."
                    ),
                );
            }
            "expect" => {
                self.push_violation(
                    line,
                    &format!(
                        "forbidden `#[expect(...)]` attribute{context} -> Do not silence compiler/clippy lints."
                    ),
                );
            }
            "ignore" => {
                self.push_violation(
                    line,
                    &format!("forbidden `#[ignore]` attribute{context} -> Do not skip tests."),
                );
            }
            "should_panic" => {
                // `#[kani::should_panic]` suppresses panic verification inside Kani harnesses.
                // Standard Rust `#[should_panic]` is allowed in unit/integration tests.
                if path_contains_ident(tokens, "kani") {
                    self.push_violation(
                        line,
                        &format!(
                            "forbidden `#[kani::should_panic]` attribute{context} -> Do not suppress panic failures in Kani harnesses."
                        ),
                    );
                }
            }
            "cfg" => {
                if let Some(TokenTree::Group(group)) = rest.first()
                    && group.delimiter() == Delimiter::Parenthesis
                {
                    let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                    if eval_cfg_predicate(&inner) == Some(false) {
                        self.push_violation(
                            line,
                            &format!(
                                "forbidden always-false `#[cfg(...)]` predicate{context} -> Do not hide code or failing tests behind dead cfg."
                            ),
                        );
                    }
                    if !self.in_kani_allowed_context()
                        && !self.allow_cfg_kani_on_current_item
                        && predicate_mentions_ident(&inner, "kani")
                    {
                        self.push_violation(
                            line,
                            &format!(
                                "forbidden `#[cfg(...kani...)]` in governed `src/` implementation{context} (P2-A) -> \
                                 Use `#[reins::requires]`/`#[reins::ensures]` attributes or place harnesses inside `#[cfg(kani)] mod` / `tests/`."
                            ),
                        );
                    }
                    self.check_verus_cfg_predicate(line, &inner, context, allow_verus_only_use);
                }
            }
            "cfg_attr" => {
                if let Some(TokenTree::Group(group)) = rest.first()
                    && group.delimiter() == Delimiter::Parenthesis
                {
                    self.inspect_cfg_attr_args(line, group.stream());
                }
            }
            _ => {}
        }
    }

    fn inspect_cfg_attr_args(&mut self, line: usize, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let parts = split_top_level_commas(&tokens);
        let Some((predicate, attrs)) = parts.split_first() else {
            return;
        };

        if eval_cfg_predicate(predicate) == Some(false) {
            self.push_violation(
                line,
                "forbidden always-false predicate in `#[cfg_attr(...)]` -> Dead conditional attributes are disallowed.",
            );
        }

        if !self.in_kani_allowed_context()
            && !self.allow_cfg_kani_on_current_item
            && predicate_mentions_ident(predicate, "kani")
        {
            let all_are_kani_contract_or_proof = attrs.iter().all(|nested| {
                extract_leading_path_last_ident(nested).is_some_and(|(id, _)| {
                    matches!(
                        id.as_str(),
                        "proof" | "proof_for_contract" | "stub_verified" | "unwind"
                    )
                })
            });
            if !all_are_kani_contract_or_proof {
                self.push_violation(
                    line,
                    "forbidden `#[cfg_attr(...kani..., ...)]` in governed `src/` implementation (P2-A) -> \
                     Use `reins_contracts::reins` attributes instead of custom Kani-only code paths.",
                );
            }
        }

        if self.in_verus_governed_src() {
            for forbidden_cfg in [
                "verus_keep_ghost",
                "verus_keep_ghost_body",
                "verus_verify_core",
            ] {
                if predicate_mentions_ident(predicate, forbidden_cfg) {
                    self.push_violation(
                        line,
                        &format!(
                            "forbidden `#[cfg_attr(...{forbidden_cfg}..., ...)]` in governed `src/` (P3-A)"
                        ),
                    );
                }
            }
            if predicate_mentions_ident(predicate, "verus_only") {
                let all_safe_verus_opts = attrs.iter().all(|nested| {
                    extract_leading_path_last_ident(nested).is_some_and(|(id, _)| {
                        matches!(
                            id.as_str(),
                            "loop_isolation"
                                | "rlimit"
                                | "spinoff_prover"
                                | "nonlinear"
                                | "bit_vector"
                                | "inline"
                                | "opaque"
                                | "auto_spec"
                                | "trigger"
                                | "reject_recursive_types"
                                | "accept_recursive_types"
                        )
                    })
                });
                if !all_safe_verus_opts {
                    self.push_violation(
                        line,
                        "forbidden `#[cfg_attr(...verus_only..., ...)]` in governed `src/` (P3-A) -> \
                         Only safe verifier tuning attributes (e.g. `verifier::loop_isolation`) are permitted under `verus_only`.",
                    );
                }
            }
        }

        for nested_attr in attrs {
            if !nested_attr.is_empty() {
                self.inspect_attr_tokens(line, nested_attr, true, false);
            }
        }
    }

    fn scan_token_stream(&mut self, stream: TokenStream, in_verus_macro: bool) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let mut idx: usize = 0;

        while let Some(tt) = tokens.get(idx) {
            match tt {
                TokenTree::Punct(p) if p.as_char() == '#' => {
                    let line = p.span().start().line;
                    // Match `#[...]` or `#![...]`.
                    let (group_opt, is_inner_attr) = match tokens.get(idx.saturating_add(1)) {
                        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket => {
                            idx = idx.saturating_add(1);
                            (Some(g), false)
                        }
                        Some(TokenTree::Punct(bang)) if bang.as_char() == '!' => {
                            match tokens.get(idx.saturating_add(2)) {
                                Some(TokenTree::Group(g))
                                    if g.delimiter() == Delimiter::Bracket =>
                                {
                                    idx = idx.saturating_add(2);
                                    (Some(g), true)
                                }
                                _ => (None, false),
                            }
                        }
                        _ => (None, false),
                    };

                    if let Some(group) = group_opt {
                        let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                        let allow_verus_use = !is_inner_attr
                            && next_item_after_attrs_is_use(&tokens, idx.saturating_add(1));
                        self.inspect_attr_tokens(line, &inner, false, allow_verus_use);
                    }
                }
                TokenTree::Ident(ident) => {
                    let name = ident.to_string();
                    if matches!(name.as_str(), "todo" | "unimplemented" | "dbg")
                        && let Some(TokenTree::Punct(bang)) = tokens.get(idx.saturating_add(1))
                        && bang.as_char() == '!'
                    {
                        let line = ident.span().start().line;
                        self.push_violation(
                            line,
                            &format!(
                                "forbidden `{name}!()` macro inside macro token stream -> Remove placeholders/debug macros."
                            ),
                        );
                    }
                    if name == "reins_proved_ops"
                        && !self.in_l3_member
                        && !self.in_proved_ops_tcb_crate
                        && self.in_verus_governed_src()
                    {
                        let line = ident.span().start().line;
                        self.push_violation(
                            line,
                            "forbidden `reins_proved_ops` reference inside macro token stream in non-L3 crate (P3-G) -> \
                             Proved zero-check primitives may ONLY be used inside `L3` Verus-verified crates.",
                        );
                    }
                    // Detect `kani::assume(...)` smuggled inside `macro_rules!`.
                    if name == "kani"
                        && let Some(TokenTree::Punct(p1)) = tokens.get(idx.saturating_add(1))
                        && let Some(TokenTree::Punct(p2)) = tokens.get(idx.saturating_add(2))
                        && p1.as_char() == ':'
                        && p2.as_char() == ':'
                        && let Some(TokenTree::Ident(fn_id)) = tokens.get(idx.saturating_add(3))
                        && fn_id == "assume"
                        && !self.in_kani_allowed_context()
                    {
                        let line = ident.span().start().line;
                        self.push_violation(
                            line,
                            "forbidden `kani::assume(...)` inside macro token stream in governed `src/` (P2-B) -> \
                             Never assume preconditions inside callee bodies; use `#[reins::requires(...)]`.",
                        );
                    }
                    // Phase 3 (P3-B): Detect Verus proof holes & unchecked axioms inside `verus! { ... }`.
                    if in_verus_macro && self.in_verus_governed_src() {
                        let prev_is_dot_or_fn = idx
                            .checked_sub(1)
                            .and_then(|p| tokens.get(p))
                            .is_some_and(|prev| {
                                matches!(prev, TokenTree::Punct(p) if p.as_char() == '.')
                                    || matches!(prev, TokenTree::Ident(id) if id == "fn")
                            });
                        if (name == "assume" || name == "admit")
                            && !prev_is_dot_or_fn
                            && next_is_call_parens(&tokens, idx.saturating_add(1))
                        {
                            let line = ident.span().start().line;
                            self.push_violation(
                                line,
                                &format!(
                                    "forbidden Verus `{name}(...)` proof hole in governed `src/` (P3-B) -> \
                                     Complete the proof with lemmas/invariants instead of assuming/admitting goals."
                                ),
                            );
                        }
                        if name == "axiom"
                            && matches!(
                                tokens.get(idx.saturating_add(1)),
                                Some(TokenTree::Ident(next_id)) if next_id == "fn"
                            )
                        {
                            let line = ident.span().start().line;
                            self.push_violation(
                                line,
                                "forbidden Verus `axiom fn` in governed `src/` (P3-B) -> \
                                 Unproven axioms invalidate deductive verification soundness.",
                            );
                        }
                        if name == "assume_specification" {
                            let line = ident.span().start().line;
                            self.push_violation(
                                line,
                                "forbidden Verus `assume_specification` in governed `src/` (P3-B) -> \
                                 Do not introduce unchecked external specifications in governed code.",
                            );
                        }
                    }
                }
                TokenTree::Group(group) => {
                    self.scan_token_stream(group.stream(), in_verus_macro);
                }
                _ => {}
            }
            idx = idx.saturating_add(1);
        }
    }
}

impl<'ast> Visit<'ast> for AuditVisitor<'_> {
    fn visit_item_use(&mut self, node: &'ast ItemUse) {
        let line = node.use_token.span.start().line;
        self.check_proved_ops_use_tree(&node.tree, line);
        let prev = self.allow_cfg_verus_only_on_current_item;
        self.allow_cfg_verus_only_on_current_item = true;
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.allow_cfg_verus_only_on_current_item = prev;
        visit::visit_use_tree(self, &node.tree);
    }

    fn visit_expr_path(&mut self, node: &'ast ExprPath) {
        if !self.in_l3_member
            && !self.in_proved_ops_tcb_crate
            && self.in_verus_governed_src()
            && node
                .path
                .segments
                .iter()
                .any(|s| s.ident == "reins_proved_ops")
        {
            let line = node
                .path
                .segments
                .first()
                .map_or(1, |s| s.ident.span().start().line);
            self.push_violation(
                line,
                "forbidden direct call to `reins_proved_ops::...` in non-L3 crate (P3-G) -> \
                 Proved zero-check primitives may ONLY be used inside `L3` Verus-verified crates.",
            );
        }
        visit::visit_expr_path(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        // Sound positive cfg check: ONLY modules gated on positive `test` / `kani`
        // (e.g. `#[cfg(test)]`, `#[cfg(kani)]`, `#[cfg(all(kani, unix))]`) are
        // exempted. Negated predicates like `#[cfg(not(test))]` or `#[cfg(not(kani))]`
        // compile in production / Verus and MUST remain fully audited!
        let is_test_or_kani_mod = has_positive_cfg_gate(&node.attrs, &["test", "kani"]);
        let prev_allow = self.allow_cfg_kani_on_current_item;
        if is_test_or_kani_mod {
            self.allow_cfg_kani_on_current_item = true;
            for attr in &node.attrs {
                self.visit_attribute(attr);
            }
            self.allow_cfg_kani_on_current_item = prev_allow;

            self.in_test_or_kani_mod_depth = self.in_test_or_kani_mod_depth.saturating_add(1);
            if let Some((_, ref items)) = node.content {
                for item in items {
                    self.visit_item(item);
                }
            }
            self.in_test_or_kani_mod_depth = self.in_test_or_kani_mod_depth.saturating_sub(1);
        } else {
            visit::visit_item_mod(self, node);
        }
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        let is_kani_harness = has_kani_proof_attr(&node.attrs);
        let is_test_fn = has_test_attr(&node.attrs);
        let prev_allow = self.allow_cfg_kani_on_current_item;

        if is_kani_harness || is_test_fn {
            self.allow_cfg_kani_on_current_item = true;
            if is_test_fn {
                self.in_test_fn_depth = self.in_test_fn_depth.saturating_add(1);
            }
            for attr in &node.attrs {
                self.visit_attribute(attr);
            }
            self.allow_cfg_kani_on_current_item = prev_allow;

            if is_kani_harness {
                self.in_kani_harness_fn_depth = self.in_kani_harness_fn_depth.saturating_add(1);
            }
            self.visit_signature(&node.sig);
            self.visit_block(&node.block);
            if is_kani_harness {
                self.in_kani_harness_fn_depth = self.in_kani_harness_fn_depth.saturating_sub(1);
            }
            if is_test_fn {
                self.in_test_fn_depth = self.in_test_fn_depth.saturating_sub(1);
            }
        } else {
            visit::visit_item_fn(self, node);
        }
    }

    fn visit_block(&mut self, block: &'ast Block) {
        if self.in_test_fn_depth > 0 {
            self.check_unpaired_platform_cfgs_in_test_block(block);
        }
        visit::visit_block(self, block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        let is_kani_harness = has_kani_proof_attr(&node.attrs);
        let prev_allow = self.allow_cfg_kani_on_current_item;

        if is_kani_harness {
            self.allow_cfg_kani_on_current_item = true;
            for attr in &node.attrs {
                self.visit_attribute(attr);
            }
            self.allow_cfg_kani_on_current_item = prev_allow;

            self.in_kani_harness_fn_depth = self.in_kani_harness_fn_depth.saturating_add(1);
            self.visit_signature(&node.sig);
            self.visit_block(&node.block);
            self.in_kani_harness_fn_depth = self.in_kani_harness_fn_depth.saturating_sub(1);
        } else {
            visit::visit_impl_item_fn(self, node);
        }
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(ref expr_path) = *call.func {
            let segs: Vec<String> = expr_path
                .path
                .segments
                .iter()
                .map(|s| s.ident.to_string())
                .collect();
            let is_kani_assume = segs.len() >= 2
                && segs.last().map(String::as_str) == Some("assume")
                && segs.iter().any(|s| s == "kani");

            if is_kani_assume {
                let line = expr_path
                    .path
                    .segments
                    .first()
                    .map_or(1, |s| s.ident.span().start().line);

                let is_literal_false = call.args.first().is_some_and(|arg| {
                    matches!(
                        arg,
                        Expr::Lit(syn::ExprLit {
                            lit: Lit::Bool(b),
                            ..
                        }) if !b.value
                    )
                });

                if is_literal_false {
                    self.push_violation(
                        line,
                        "forbidden `kani::assume(false)` (P2-B) -> Trivial vacuous assumptions invalidate formal verification.",
                    );
                } else if !self.in_kani_allowed_context() {
                    self.push_violation(
                        line,
                        "forbidden `kani::assume(...)` inside governed `src/` implementation (P2-B) -> \
                         Preconditions belong on function signatures via `#[reins::requires(...)]`, never as callee-body assumptions.",
                    );
                }
            }
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        let line = attr.pound_token.span.start().line;
        if let Some(last_seg) = attr.path().segments.last() {
            let name = last_seg.ident.to_string();
            let path_tokens: Vec<TokenTree> = quote_path_idents(attr.path());
            self.check_verus_forbidden_attr(line, name.as_str(), &path_tokens, "");
            match name.as_str() {
                "allow" => {
                    self.push_violation(
                        line,
                        "forbidden `#[allow(...)]` attribute -> Fix the underlying issue instead of silencing lints.",
                    );
                }
                "expect" => {
                    self.push_violation(
                        line,
                        "forbidden `#[expect(...)]` attribute -> Do not silence compiler/clippy lints.",
                    );
                }
                "ignore" => {
                    self.push_violation(
                        line,
                        "forbidden `#[ignore]` attribute -> Do not skip tests.",
                    );
                }
                "should_panic" => {
                    let is_kani = attr.path().segments.iter().any(|s| s.ident == "kani");
                    if is_kani {
                        self.push_violation(
                            line,
                            "forbidden `#[kani::should_panic]` attribute -> Do not suppress panic failures in Kani proof harnesses.",
                        );
                    }
                }
                "path" => {
                    self.check_path_attr(line, attr);
                }
                "cfg" => {
                    if let Meta::List(ref list) = attr.meta {
                        let inner: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
                        if eval_cfg_predicate(&inner) == Some(false) {
                            self.push_violation(
                                line,
                                "forbidden always-false `#[cfg(...)]` predicate -> Do not hide code or failing tests behind dead cfg.",
                            );
                        }
                        if self.in_test_fn_depth > 0
                            && let Some(off_target) = find_off_matrix_target_cfg(&inner)
                        {
                            self.push_violation(
                                line,
                                &format!(
                                    "forbidden off-matrix platform `#[cfg(...)]` (`{off_target}`) in `#[test]` (E2-B) -> \
                                     Do not silence tests behind targets outside the supported CI matrix (linux/macos/windows, x86_64/aarch64)."
                                ),
                            );
                        }
                        if !self.in_kani_allowed_context()
                            && !self.allow_cfg_kani_on_current_item
                            && predicate_mentions_ident(&inner, "kani")
                        {
                            self.push_violation(
                                line,
                                "forbidden `#[cfg(...kani...)]` in governed `src/` implementation (P2-A) -> \
                                 Do not diverge behavior under Kani; use `#[reins::requires]`/`#[reins::ensures]` or place harnesses in `#[cfg(kani)] mod` / `tests/`.",
                            );
                        }
                        self.check_verus_cfg_predicate(
                            line,
                            &inner,
                            "",
                            self.allow_cfg_verus_only_on_current_item,
                        );
                    }
                }
                "cfg_attr" => {
                    if let Meta::List(ref list) = attr.meta {
                        self.inspect_cfg_attr_args(line, list.tokens.clone());
                    }
                }
                _ => {}
            }
        }
        visit::visit_attribute(self, attr);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        let line = mac.bang_token.span.start().line;
        let mut is_verus_macro = false;
        if let Some(last_seg) = mac.path.segments.last() {
            let name = last_seg.ident.to_string();
            if matches!(name.as_str(), "verus" | "verus_") {
                is_verus_macro = true;
            }
            match name.as_str() {
                "todo" => {
                    self.push_violation(
                        line,
                        "forbidden `todo!()` placeholder -> Complete implementation before verification.",
                    );
                }
                "unimplemented" => {
                    self.push_violation(
                        line,
                        "forbidden `unimplemented!()` placeholder -> Complete implementation before verification.",
                    );
                }
                "dbg" => {
                    self.push_violation(
                        line,
                        "forbidden `dbg!()` debug macro -> Remove debug macros before verification.",
                    );
                }
                "include" => {
                    if let Ok(lit_str) = syn::parse2::<syn::LitStr>(mac.tokens.clone()) {
                        let val = lit_str.value();
                        let norm = val.replace('\\', "/");
                        let is_abs = Path::new(&val).is_absolute() || norm.starts_with('/');
                        let escapes = norm.split('/').any(|seg| seg == "..");
                        if is_abs || escapes {
                            self.push_violation(
                                line,
                                &format!(
                                    "forbidden `include!(\"{val}\")` escaping module tree (P2-D) -> Keep all source files inside audited workspace directories."
                                ),
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        // Also scan tokens inside macro definitions / invocations (prevents smuggling
        // `#[ignore]`, `todo!()`, `kani::assume`, or Verus `assume`/`admit`/`#[verus::trusted]`
        // inside `macro_rules!` or `verus! { ... }`).
        self.scan_token_stream(mac.tokens.clone(), is_verus_macro);
        visit::visit_macro(self, mac);
    }
}

fn quote_path_idents(path: &syn::Path) -> Vec<TokenTree> {
    let mut out = Vec::new();
    for (idx, seg) in path.segments.iter().enumerate() {
        if idx > 0 {
            out.push(TokenTree::Punct(proc_macro2::Punct::new(
                ':',
                proc_macro2::Spacing::Joint,
            )));
            out.push(TokenTree::Punct(proc_macro2::Punct::new(
                ':',
                proc_macro2::Spacing::Alone,
            )));
        }
        out.push(TokenTree::Ident(seg.ident.clone()));
    }
    out
}

/// Checks whether the item immediately following one or more `#[...]` attributes
/// inside a macro token stream (like `verus! { ... }`) is a `use` import.
fn next_item_after_attrs_is_use(tokens: &[TokenTree], mut idx: usize) -> bool {
    loop {
        match tokens.get(idx) {
            Some(TokenTree::Punct(p)) if p.as_char() == '#' => {
                if matches!(
                    tokens.get(idx.saturating_add(1)),
                    Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
                ) {
                    idx = idx.saturating_add(2);
                    continue;
                }
                return false;
            }
            Some(TokenTree::Ident(id)) if id == "pub" => {
                idx = idx.saturating_add(1);
                if matches!(
                    tokens.get(idx),
                    Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis
                ) {
                    idx = idx.saturating_add(1);
                }
            }
            Some(TokenTree::Ident(id)) => return id == "use",
            _ => return false,
        }
    }
}

/// Checks whether `tokens[start..]` begins with `(` directly or after an optional
/// turbofish generic argument list (`::<...>(...)`), catching `admit::<()>()` and
/// `assume::<bool>(false)` inside `verus! { ... }`.
fn next_is_call_parens(tokens: &[TokenTree], mut idx: usize) -> bool {
    if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
        (tokens.get(idx), tokens.get(idx.saturating_add(1)))
        && p1.as_char() == ':'
        && p2.as_char() == ':'
        && matches!(
            tokens.get(idx.saturating_add(2)),
            Some(TokenTree::Punct(lt)) if lt.as_char() == '<'
        )
    {
        idx = idx.saturating_add(2);
        let mut depth: usize = 0;
        while let Some(tok) = tokens.get(idx) {
            if let TokenTree::Punct(p) = tok {
                match p.as_char() {
                    '<' => depth = depth.saturating_add(1),
                    '>' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            idx = idx.saturating_add(1);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            idx = idx.saturating_add(1);
        }
    }
    matches!(
        tokens.get(idx),
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis
    )
}

impl AuditVisitor<'_> {
    fn check_unpaired_platform_cfgs_in_test_block(&mut self, block: &Block) {
        let mut platform_stmts: Vec<(usize, String)> = Vec::new();
        for stmt in &block.stmts {
            for attr in stmt_attributes(stmt) {
                if attr.path().is_ident("cfg")
                    && let Meta::List(ref list) = attr.meta
                {
                    let inner: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
                    if cfg_mentions_platform_key(&inner) {
                        let line = attr.pound_token.span.start().line;
                        let compact = compact_tokens(&inner);
                        platform_stmts.push((line, compact));
                    }
                }
            }
        }

        for (line, pred) in &platform_stmts {
            let complement = complement_cfg_compact(pred);
            let has_pair = platform_stmts.iter().any(|(_, other)| other == &complement);
            if !has_pair {
                self.push_violation(
                    *line,
                    &format!(
                        "forbidden unpaired platform `#[cfg({pred})]` inside `#[test]` body (E2-B) -> \
                         Pair platform-specific test branches with `#[cfg({complement})]` so every target executes assertions."
                    ),
                );
            }
        }
    }
}

fn stmt_attributes(stmt: &Stmt) -> &[Attribute] {
    match stmt {
        Stmt::Local(local) => &local.attrs,
        Stmt::Macro(mac) => &mac.attrs,
        Stmt::Expr(expr, _) => expr_attributes(expr),
        Stmt::Item(item) => item_attributes(item),
    }
}

fn expr_attributes(expr: &Expr) -> &[Attribute] {
    match expr {
        Expr::Array(e) => &e.attrs,
        Expr::Assign(e) => &e.attrs,
        Expr::Async(e) => &e.attrs,
        Expr::Await(e) => &e.attrs,
        Expr::Binary(e) => &e.attrs,
        Expr::Block(e) => &e.attrs,
        Expr::Break(e) => &e.attrs,
        Expr::Call(e) => &e.attrs,
        Expr::Cast(e) => &e.attrs,
        Expr::Closure(e) => &e.attrs,
        Expr::Const(e) => &e.attrs,
        Expr::Continue(e) => &e.attrs,
        Expr::Field(e) => &e.attrs,
        Expr::ForLoop(e) => &e.attrs,
        Expr::Group(e) => &e.attrs,
        Expr::If(e) => &e.attrs,
        Expr::Index(e) => &e.attrs,
        Expr::Let(e) => &e.attrs,
        Expr::Lit(e) => &e.attrs,
        Expr::Loop(e) => &e.attrs,
        Expr::Macro(e) => &e.attrs,
        Expr::Match(e) => &e.attrs,
        Expr::MethodCall(e) => &e.attrs,
        Expr::Paren(e) => &e.attrs,
        Expr::Path(e) => &e.attrs,
        Expr::Range(e) => &e.attrs,
        Expr::RawAddr(e) => &e.attrs,
        Expr::Reference(e) => &e.attrs,
        Expr::Repeat(e) => &e.attrs,
        Expr::Return(e) => &e.attrs,
        Expr::Struct(e) => &e.attrs,
        Expr::Try(e) => &e.attrs,
        Expr::TryBlock(e) => &e.attrs,
        Expr::Tuple(e) => &e.attrs,
        Expr::Unary(e) => &e.attrs,
        Expr::Unsafe(e) => &e.attrs,
        Expr::While(e) => &e.attrs,
        Expr::Yield(e) => &e.attrs,
        _ => &[],
    }
}

fn item_attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::TraitAlias(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

fn compact_tokens(tokens: &[TokenTree]) -> String {
    let mut out = String::new();
    for tt in tokens {
        match tt {
            TokenTree::Group(g) => {
                let (open, close) = match g.delimiter() {
                    Delimiter::Parenthesis => ('(', ')'),
                    Delimiter::Brace => ('{', '}'),
                    Delimiter::Bracket => ('[', ']'),
                    Delimiter::None => ('\0', '\0'),
                };
                if open != '\0' {
                    out.push(open);
                }
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                out.push_str(&compact_tokens(&inner));
                if close != '\0' {
                    out.push(close);
                }
            }
            other => {
                out.push_str(&other.to_string());
            }
        }
    }
    out
}

fn complement_cfg_compact(compact: &str) -> String {
    if let Some(inner) = compact
        .strip_prefix("not(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        // Only strip outer `not(...)` if the opening `(` closes at the very end.
        let mut depth: usize = 0;
        let mut balanced = true;
        for ch in inner.chars() {
            match ch {
                '(' => depth = depth.saturating_add(1),
                ')' => {
                    if depth == 0 {
                        balanced = false;
                        break;
                    }
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
        }
        if balanced && depth == 0 {
            return String::from(inner);
        }
    }
    format!("not({compact})")
}

fn cfg_mentions_platform_key(tokens: &[TokenTree]) -> bool {
    for tt in tokens {
        match tt {
            TokenTree::Ident(id)
                if matches!(
                    id.to_string().as_str(),
                    "target_os"
                        | "target_arch"
                        | "target_family"
                        | "target_env"
                        | "unix"
                        | "windows"
                ) =>
            {
                return true;
            }
            TokenTree::Group(g) => {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                if cfg_mentions_platform_key(&inner) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Returns `Some("key = \"value\"")` if a `cfg(...)` predicate references a target
/// outside the supported cross-platform CI matrix (`linux`/`macos`/`windows`,
/// `x86_64`/`aarch64`, `unix`/`windows`, `gnu`/`msvc`/`musl`).
fn find_off_matrix_target_cfg(tokens: &[TokenTree]) -> Option<String> {
    let mut idx: usize = 0;
    while let Some(tt) = tokens.get(idx) {
        match tt {
            TokenTree::Ident(id) => {
                let key = id.to_string();
                if matches!(
                    key.as_str(),
                    "target_os" | "target_arch" | "target_family" | "target_env"
                ) && matches!(
                    tokens.get(idx.saturating_add(1)),
                    Some(TokenTree::Punct(p)) if p.as_char() == '='
                ) && let Some(TokenTree::Literal(lit)) = tokens.get(idx.saturating_add(2))
                    && let Ok(lit_str) = syn::parse_str::<syn::LitStr>(&lit.to_string())
                {
                    let val = lit_str.value();
                    let allowed = match key.as_str() {
                        "target_os" => matches!(val.as_str(), "linux" | "macos" | "windows"),
                        "target_arch" => matches!(val.as_str(), "x86_64" | "aarch64"),
                        "target_family" => matches!(val.as_str(), "unix" | "windows"),
                        "target_env" => matches!(val.as_str(), "gnu" | "msvc" | "musl"),
                        _ => true,
                    };
                    if !allowed {
                        return Some(format!("{key} = \"{val}\""));
                    }
                }
            }
            TokenTree::Group(g) => {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                if let Some(found) = find_off_matrix_target_cfg(&inner) {
                    return Some(found);
                }
            }
            _ => {}
        }
        idx = idx.saturating_add(1);
    }
    None
}

/// Returns `true` ONLY when `tokens` is a sound **positive** `cfg(...)` predicate
/// that logically requires at least one flag in `allowed` (e.g. `test` or `kani`)
/// to be enabled for the item to compile.
///
/// Crucially:
/// - `#[cfg(test)]` -> `true`
/// - `#[cfg(kani)]` -> `true`
/// - `#[cfg(any(test, kani))]` -> `true`
/// - `#[cfg(all(kani, unix))]` -> `true`
/// - `#[cfg(not(test))]` -> `false` (compiles in production and Verus!)
/// - `#[cfg(not(kani))]` -> `false` (compiles in production, tests, and Verus!)
/// - `#[cfg(any(test, all()))]` -> `false` (compiles unconditionally!)
pub(crate) fn cfg_predicate_requires_any_of(tokens: &[TokenTree], allowed: &[&str]) -> bool {
    match tokens {
        [TokenTree::Ident(ident)] => allowed.contains(&ident.to_string().as_str()),
        [TokenTree::Ident(op), TokenTree::Group(group)]
            if group.delimiter() == Delimiter::Parenthesis =>
        {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            let args = split_top_level_commas(&inner);
            match op.to_string().as_str() {
                "all" => args
                    .iter()
                    .any(|arg| cfg_predicate_requires_any_of(arg, allowed)),
                "any" => {
                    !args.is_empty()
                        && args
                            .iter()
                            .all(|arg| cfg_predicate_requires_any_of(arg, allowed))
                }
                // `not(...)` can NEVER positively guarantee a flag is enabled (fail-closed).
                _ => false,
            }
        }
        _ => false,
    }
}

/// Checks whether `attrs` contains a sound positive `#[cfg(...)]` gate that
/// restricts compilation strictly to one of the flags in `allowed`.
pub(crate) fn has_positive_cfg_gate(attrs: &[Attribute], allowed: &[&str]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && matches!(attr.meta, Meta::List(ref list) if {
                let inner: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
                cfg_predicate_requires_any_of(&inner, allowed)
            })
    })
}

pub(crate) fn has_kani_proof_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if is_kani_proof_path(attr.path()) {
            return true;
        }
        if attr.path().is_ident("cfg_attr")
            && let Meta::List(ref list) = attr.meta
        {
            let tokens: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
            let parts = split_top_level_commas(&tokens);
            if let Some((_, nested)) = parts.split_first() {
                return nested.iter().any(|item| {
                    extract_leading_path_last_ident(item).is_some_and(|(id, _)| {
                        matches!(id.as_str(), "proof" | "proof_for_contract")
                            && path_contains_ident(item, "kani")
                    })
                });
            }
        }
        false
    })
}

fn has_test_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|s| s.ident == "test")
    })
}

fn is_kani_proof_path(path: &syn::Path) -> bool {
    let segs: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    segs.iter().any(|s| s == "kani")
        && segs
            .last()
            .is_some_and(|last| matches!(last.as_str(), "proof" | "proof_for_contract"))
}

fn path_contains_ident(tokens: &[TokenTree], needle: &str) -> bool {
    let mut idx: usize = 0;
    if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
        (tokens.first(), tokens.get(1))
        && p1.as_char() == ':'
        && p2.as_char() == ':'
    {
        idx = 2;
    }
    while let Some(TokenTree::Ident(id)) = tokens.get(idx) {
        if id == needle {
            return true;
        }
        idx = idx.saturating_add(1);
        if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
            (tokens.get(idx), tokens.get(idx.saturating_add(1)))
            && p1.as_char() == ':'
            && p2.as_char() == ':'
        {
            idx = idx.saturating_add(2);
            continue;
        }
        break;
    }
    false
}

pub(crate) fn predicate_mentions_ident(tokens: &[TokenTree], needle: &str) -> bool {
    for tt in tokens {
        match tt {
            TokenTree::Ident(id) if id == needle => return true,
            TokenTree::Group(group) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                if predicate_mentions_ident(&inner, needle) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Splits a token slice at top-level `,` punctuation.
pub(crate) fn split_top_level_commas(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
    let mut out = Vec::new();
    let mut start: usize = 0;

    for (idx, tt) in tokens.iter().enumerate() {
        if let TokenTree::Punct(p) = tt
            && p.as_char() == ','
        {
            if let Some(slice) = tokens.get(start..idx) {
                out.push(slice);
            }
            start = idx.saturating_add(1);
        }
    }

    if let Some(tail) = tokens.get(start..)
        && !tail.is_empty()
    {
        out.push(tail);
    }
    out
}

/// Extracts the final identifier of a leading Rust path (e.g. `core::prelude::v1::ignore` -> `ignore`)
/// and returns the remaining tokens after the path.
pub(crate) fn extract_leading_path_last_ident(
    tokens: &[TokenTree],
) -> Option<(String, &[TokenTree])> {
    let mut idx: usize = 0;
    let mut last_ident: Option<String> = None;

    // Optional leading `::`.
    if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
        (tokens.first(), tokens.get(1))
        && p1.as_char() == ':'
        && p2.as_char() == ':'
    {
        idx = 2;
    }

    while let Some(TokenTree::Ident(id)) = tokens.get(idx) {
        last_ident = Some(id.to_string());
        idx = idx.saturating_add(1);

        if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
            (tokens.get(idx), tokens.get(idx.saturating_add(1)))
            && p1.as_char() == ':'
            && p2.as_char() == ':'
        {
            idx = idx.saturating_add(2);
            continue;
        }
        break;
    }

    let ident = last_ident?;
    let rest = tokens.get(idx..)?;
    Some((ident, rest))
}

/// Three-valued static evaluator for `cfg(...)` boolean predicates:
/// - `Some(false)`: statically always false (`any()`, `false`, `not(all())`, `all(..., false)`).
/// - `Some(true)`: statically always true (`all()`, `true`, `not(any())`).
/// - `None`: depends on target/feature/profile (`test`, `kani`, `debug_assertions`, etc.).
fn eval_cfg_predicate(tokens: &[TokenTree]) -> Option<bool> {
    match tokens {
        [TokenTree::Ident(ident)] => match ident.to_string().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
        [TokenTree::Ident(op), TokenTree::Group(group)]
            if group.delimiter() == Delimiter::Parenthesis =>
        {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            let args = split_top_level_commas(&inner);
            match op.to_string().as_str() {
                "not" => {
                    if args.len() == 1
                        && let Some(arg) = args.first()
                    {
                        eval_cfg_predicate(arg).map(|b| !b)
                    } else {
                        None
                    }
                }
                "all" => {
                    let mut all_true = true;
                    for arg in &args {
                        match eval_cfg_predicate(arg) {
                            Some(false) => return Some(false),
                            Some(true) => {}
                            None => all_true = false,
                        }
                    }
                    if all_true { Some(true) } else { None }
                }
                "any" => {
                    let mut all_false = true;
                    for arg in &args {
                        match eval_cfg_predicate(arg) {
                            Some(true) => return Some(true),
                            Some(false) => {}
                            None => all_false = false,
                        }
                    }
                    if all_false { Some(false) } else { None }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_e2_cfg_attr_ignore_and_dead_cfg_and_expect() {
        let sneaky = r#"
            #[cfg_attr(all(), ignore)]
            #[test]
            fn hidden_test_1() {}

            #[cfg(any())]
            #[test]
            fn hidden_test_2() {}

            #[cfg(false)]
            fn hidden_fn_3() {}

            #[cfg(all(test, not(all())))]
            fn hidden_fn_4() {}

            #[cfg_attr(test, cfg_attr(all(), allow(clippy::unwrap_used)))]
            fn sneaky_allow() {}

            #[expect(dead_code)]
            fn sneaky_expect() {}

            macro_rules! smuggle {
                () => {
                    #[ignore]
                    #[test]
                    fn smuggled() {
                        todo!();
                    }
                };
            }
        "#;

        let violations = audit_rust_source("tests/sneaky.rs", sneaky).expect("valid Rust");
        assert!(
            violations.len() >= 8,
            "expected all sneaky bypasses to be caught, got: {violations:?}"
        );
    }

    #[test]
    fn catches_phase2_kani_divergence_vacuous_assume_and_path_escape() {
        let sneaky_src = r#"
            #[path = "../outside.rs"]
            mod escaped;

            pub fn decode_fast(x: u8) -> u8 {
                #[cfg(kani)]
                {
                    return 0;
                }
                kani::assume(x > 0);
                x
            }

            #[cfg(kani)]
            mod kani_proofs {
                #[kani::proof]
                #[kani::should_panic]
                fn vacuous() {
                    kani::assume(false);
                }
            }
        "#;

        let violations =
            audit_rust_source("crates/demo/src/fast.rs", sneaky_src).expect("valid Rust");
        assert!(
            violations.iter().any(|v| v.contains("P2-D")),
            "expected #[path] escape violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("P2-A")),
            "expected #[cfg(kani)] divergence violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("P2-B")),
            "expected kani::assume violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("kani::should_panic")),
            "expected #[kani::should_panic] violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("kani::assume(false)")),
            "expected kani::assume(false) violation, got: {violations:?}"
        );
    }

    #[test]
    fn ignores_block_comments_raw_strings_and_valid_cfgs() {
        let clean = r###"
            /*
             * Multi-line block comment mentioning #[allow(unused)], #[ignore],
             * #[cfg(any())], and todo!() — must NOT trigger false positives!
             /* nested block comment: #[cfg_attr(all(), ignore)] */
             */
            const RAW: &str = r#"#[allow(clippy::unwrap_used)] #[ignore] todo!()"#;
            const QUOTE: char = '"'; // #[ignore] in comment after char literal

            #[cfg(debug_assertions)]
            fn debug_only() {}

            #[cfg(kani)]
            mod kani_proofs {
                #[kani::proof]
                fn valid_harness() {
                    let x: u8 = kani::any();
                    kani::assume(x < 10);
                }
            }

            #[cfg(test)]
            mod tests {
                #[test]
                fn ok() {}
            }
        "###;

        let violations = audit_rust_source("src/clean.rs", clean).expect("valid Rust");
        assert!(
            violations.is_empty(),
            "unexpected false positives: {violations:?}"
        );
    }

    #[test]
    fn catches_phase3_verus_divergence_proof_holes_and_trusted_smuggling() {
        let sneaky_verus = r#"
            #[verus::trusted]
            mod trusted_hole {}

            verus! {
                pub proof fn bad_proof() {
                    assume(false);
                    admit();
                }

                pub axiom fn sneaky_axiom();

                #[verifier::external_body]
                pub fn fake_verified() -> u8 {
                    #[cfg(verus_only)]
                    {
                        return 0;
                    }
                    42
                }
            }
        "#;

        let violations =
            audit_rust_source("crates/kernel/src/decode.rs", sneaky_verus).expect("valid Rust");
        assert!(
            violations.iter().any(|v| v.contains("P3-A")),
            "expected verus_only divergence violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("assume(")),
            "expected assume() violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("admit(")),
            "expected admit() violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("axiom fn")),
            "expected axiom fn violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("external_body")),
            "expected external_body violation, got: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("verus::trusted")),
            "expected verus::trusted violation, got: {violations:?}"
        );
    }

    #[test]
    fn allows_clean_verus_only_ghost_use_imports() {
        let clean_verus = r#"
            #[cfg(verus_only)]
            use crate::spec_codec::decode_spec;

            verus! {
                #[cfg(verus_only)]
                use crate::spec_codec::spec_copy_back;

                pub fn ok_fn(x: u8) -> (r: u8)
                    ensures r == x,
                {
                    x
                }
            }
        "#;

        let violations =
            audit_rust_source("crates/kernel/src/decode.rs", clean_verus).expect("valid Rust");
        assert!(
            violations.is_empty(),
            "unexpected false positives on clean verus_only use: {violations:?}"
        );
    }

    #[test]
    fn catches_negated_cfg_not_test_and_not_kani_exemption_bypasses() {
        let sneaky = r#"
            #[cfg(not(test))]
            pub mod sneaky_l2 {
                pub fn divergent(x: u8) -> u8 {
                    #[cfg(kani)]
                    {
                        return 0;
                    }
                    x
                }
            }

            #[cfg(not(kani))]
            pub mod sneaky_l3 {
                use vstd::prelude::*;
                verus! {
                    #[verus::trusted]
                    #[verifier::external_body]
                    pub fn lying_verified(x: u8) -> (r: u8)
                        ensures r == 0u8,
                    {
                        x
                    }

                    pub proof fn turbofish_hole() {
                        admit::<()>();
                    }
                }
            }

            #[cfg(any(test, all()))]
            pub mod sneaky_any_all {
                #[trusted]
                pub fn bare_trusted() {}
            }
        "#;

        let violations =
            audit_rust_source("crates/kernel/src/decode.rs", sneaky).expect("valid Rust");
        assert!(
            violations.iter().any(|v| v.contains("P2-A")),
            "must catch #[cfg(kani)] inside #[cfg(not(test))] mod: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("trusted")),
            "must catch #[verus::trusted] inside #[cfg(not(kani))] mod: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("external_body")),
            "must catch #[verifier::external_body] inside #[cfg(not(kani))] mod: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("admit(")),
            "must catch turbofish admit::<()>() inside verus!: {violations:?}"
        );
        assert!(
            violations.iter().filter(|v| v.contains("trusted")).count() >= 2,
            "must also catch bare #[trusted] inside #[cfg(any(test, all()))] mod: {violations:?}"
        );
    }

    #[test]
    fn catches_unpaired_and_off_matrix_platform_cfgs_in_tests_while_allowing_paired() {
        let sneaky_test = r#"
            #[test]
            fn silenced_by_freebsd() {
                #[cfg(target_os = "freebsd")]
                {
                    assert_eq!(1, 2);
                }
            }

            #[test]
            fn silenced_by_unpaired_macos() {
                #[cfg(target_os = "macos")]
                {
                    assert_eq!(1, 2);
                }
            }
        "#;

        let violations =
            audit_rust_source("crates/demo/tests/sneaky.rs", sneaky_test).expect("valid Rust");
        assert!(
            violations.iter().any(|v| v.contains("off-matrix")),
            "must catch off-matrix target_os = \"freebsd\": {violations:?}"
        );
        assert!(
            violations.iter().filter(|v| v.contains("unpaired")).count() >= 2,
            "must catch unpaired platform cfgs in test bodies: {violations:?}"
        );

        let valid_paired_test = r#"
            #[test]
            fn cross_platform_paired() {
                #[cfg(not(all(target_os = "windows", target_env = "gnu")))]
                {
                    assert_eq!(1, 1);
                }
                #[cfg(all(target_os = "windows", target_env = "gnu"))]
                {
                    assert_eq!(1, 1);
                }
            }
        "#;

        let clean_violations =
            audit_rust_source("crates/demo/tests/valid.rs", valid_paired_test).expect("valid Rust");
        assert!(
            clean_violations.is_empty(),
            "paired platform cfgs must be allowed: {clean_violations:?}"
        );
    }

    #[test]
    fn catches_p3g_proved_ops_in_non_l3_and_verus_alias_and_include_escape() {
        let sneaky_non_l3 = r#"
            use reins_proved_ops::slice_get_unchecked;
            include!("../outside.rs");

            pub fn bad(s: &[u8]) -> u8 {
                *reins_proved_ops::slice_get_unchecked(s, 0)
            }
        "#;
        let violations =
            audit_rust_source("crates/demo/src/bad.rs", sneaky_non_l3).expect("valid Rust");
        assert!(
            violations.iter().any(|v| v.contains("P3-G")),
            "must catch reins_proved_ops in non-L3 crate: {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.contains("P2-D")),
            "must catch escaping include!(\"../outside.rs\"): {violations:?}"
        );

        let sneaky_alias = r#"
            use vstd::prelude::verus as v;
            v! {
                pub fn hidden() -> u8 { 1 }
            }
        "#;
        let alias_violations =
            audit_rust_source("crates/kernel/src/bad.rs", sneaky_alias).expect("valid Rust");
        assert!(
            alias_violations.iter().any(|v| v.contains("P3-C")),
            "must catch renamed verus! macro import: {alias_violations:?}"
        );

        let valid_l3_proved_ops = r#"
            use reins_proved_ops::slice_get_unchecked;
            use vstd::prelude::*;
            verus! {
                pub fn ok(s: &[u8]) -> (r: Option<u8>)
                    ensures true,
                {
                    if s.len() > 0 {
                        Some(*slice_get_unchecked(s, 0))
                    } else {
                        None
                    }
                }
            }
        "#;
        let l3_violations =
            audit_rust_source("crates/reins-verus-kernel/src/ok.rs", valid_l3_proved_ops)
                .expect("valid Rust");
        assert!(
            l3_violations.is_empty(),
            "clean L3 usage of reins_proved_ops must pass: {l3_violations:?}"
        );
    }
}
