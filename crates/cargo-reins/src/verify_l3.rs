//! Phase 3 (Assurance Level L3) static Verus deductive-verification coverage
//! audit, deterministic Verus item inventory collector (`reins.lock` v3 `[verus]`),
//! and `cargo verus verify -- --no-cheating` execution gate.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{ImplItemFn, ItemFn, ItemImpl, ItemMacro, ItemMod, Type, Visibility};

use crate::audit::{
    cfg_predicate_requires_any_of, collect_rs_files, extract_leading_path_last_ident,
    has_positive_cfg_gate,
};
use crate::config::{
    MemberInfo, ReinsConfig, WorkspaceInfo, apply_fallback_tmp_if_needed, normalize_rel_path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerusFnKind {
    Spec,
    Proof,
    Exec,
}

impl VerusFnKind {
    const fn tag(self) -> &'static str {
        match self {
            Self::Spec => "spec",
            Self::Proof => "proof",
            Self::Exec => "exec",
        }
    }
}

#[derive(Debug, Clone)]
struct VerusItemRecord {
    crate_name: String,
    file: String,
    line: usize,
    kind: VerusFnKind,
    is_pub: bool,
    display_name: String,
    has_requires_clause: bool,
    has_spec_clause: bool,
    clauses: String,
    in_spec_file: bool,
}

impl VerusItemRecord {
    fn lock_entry(&self) -> String {
        format!(
            "{}::{}::{}",
            self.crate_name,
            self.kind.tag(),
            self.display_name
        )
    }
}

#[derive(Debug, Clone)]
struct UnverifiedPubFn {
    file: String,
    line: usize,
    display_name: String,
    is_private_proved_ops_violation: bool,
}

struct VerusFileCollector<'a> {
    crate_name: &'a str,
    rel_path: &'a str,
    in_spec_file: bool,
    forbid_private_fn_outside_verus: bool,
    current_impl_type: Option<String>,
    in_trait_impl: bool,
    skip_depth: usize,
    verus_items: Vec<VerusItemRecord>,
    unverified_pub_fns: Vec<UnverifiedPubFn>,
}

impl VerusFileCollector<'_> {
    fn scan_verus_tokens(
        &mut self,
        stream: TokenStream,
        owner_type: Option<&str>,
        in_trait_impl: bool,
    ) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let mut idx: usize = 0;

        let mut is_pub = false;
        let mut is_spec = false;
        let mut is_proof = false;
        let mut skip_next_item = false;

        while let Some(tt) = tokens.get(idx) {
            match tt {
                // Skip `#[...]` / `#![...]` attributes and record `#[cfg(test)]` / `#[cfg(kani)]`.
                TokenTree::Punct(p) if p.as_char() == '#' => {
                    let group_opt = match tokens.get(idx.saturating_add(1)) {
                        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket => {
                            idx = idx.saturating_add(1);
                            Some(g)
                        }
                        Some(TokenTree::Punct(bang)) if bang.as_char() == '!' => {
                            match tokens.get(idx.saturating_add(2)) {
                                Some(TokenTree::Group(g))
                                    if g.delimiter() == Delimiter::Bracket =>
                                {
                                    idx = idx.saturating_add(2);
                                    Some(g)
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some(group) = group_opt {
                        let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                        if attr_tokens_is_test_or_kani_cfg(&inner) {
                            skip_next_item = true;
                        }
                    }
                    idx = idx.saturating_add(1);
                }
                TokenTree::Ident(ident) => {
                    let word = ident.to_string();
                    match word.as_str() {
                        "pub" => {
                            // `pub(crate)` / `pub(super)` is restricted visibility, not public API.
                            if let Some(TokenTree::Group(g)) = tokens.get(idx.saturating_add(1))
                                && g.delimiter() == Delimiter::Parenthesis
                            {
                                idx = idx.saturating_add(2);
                            } else {
                                is_pub = true;
                                idx = idx.saturating_add(1);
                            }
                        }
                        "spec" => {
                            is_spec = true;
                            idx = idx.saturating_add(1);
                        }
                        "proof" => {
                            is_proof = true;
                            idx = idx.saturating_add(1);
                        }
                        "open" | "closed" | "uninterp" | "broadcast" | "exec" | "const"
                        | "unsafe" | "async" | "default" | "axiom" => {
                            idx = idx.saturating_add(1);
                        }
                        "fn" => {
                            let line = ident.span().start().line;
                            let fn_name = match tokens.get(idx.saturating_add(1)) {
                                Some(TokenTree::Ident(name_id)) => name_id.to_string(),
                                _ => {
                                    idx = idx.saturating_add(1);
                                    is_pub = false;
                                    is_spec = false;
                                    is_proof = false;
                                    skip_next_item = false;
                                    continue;
                                }
                            };

                            // Scan function signature up to `{ ... }` or `;` looking for `requires`/`ensures`/`returns`.
                            let mut scan = idx.saturating_add(2);
                            let mut has_requires_clause = false;
                            let mut has_spec_clause = false;
                            let mut seen_params = false;
                            while let Some(tok) = tokens.get(scan) {
                                match tok {
                                    TokenTree::Group(g)
                                        if g.delimiter() == Delimiter::Parenthesis =>
                                    {
                                        seen_params = true;
                                        scan = scan.saturating_add(1);
                                    }
                                    // A match/quantifier block in an ensures clause is followed
                                    // by a comma or by the actual function body.
                                    TokenTree::Group(g) if seen_params && g.delimiter()==Delimiter::Brace &&
                                        tokens.get(scan.saturating_add(1)).is_some_and(|t|
                                            matches!(t,TokenTree::Punct(p) if p.as_char()==',') ||
                                            matches!(t,TokenTree::Group(next) if next.delimiter()==Delimiter::Brace))=>{
                                        scan=scan.saturating_add(1);
                                    }
                                    TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                                        scan = scan.saturating_add(1);
                                        break;
                                    }
                                    TokenTree::Punct(p) if p.as_char() == ';' => {
                                        scan = scan.saturating_add(1);
                                        break;
                                    }
                                    TokenTree::Ident(kw) if seen_params => {
                                        let s = kw.to_string();
                                        if s == "requires" {
                                            has_requires_clause = true;
                                        } else if s == "ensures" || s == "returns" {
                                            let next = tokens.get(scan.saturating_add(1));
                                            has_spec_clause = next.is_some_and(|tok| !matches!(tok,TokenTree::Ident(id) if id=="true" || id=="false"));
                                        }
                                        scan = scan.saturating_add(1);
                                    }
                                    _ => {
                                        scan = scan.saturating_add(1);
                                    }
                                }
                            }

                            if !skip_next_item {
                                let kind = if is_spec {
                                    VerusFnKind::Spec
                                } else if is_proof {
                                    VerusFnKind::Proof
                                } else {
                                    VerusFnKind::Exec
                                };
                                let display_name = match owner_type {
                                    Some(ty) => format!("{ty}::{fn_name}"),
                                    None => fn_name,
                                };
                                // Trait impl methods inherit trait visibility rather than inherent `pub fn`.
                                let record_pub = is_pub && !in_trait_impl;
                                self.verus_items.push(VerusItemRecord {
                                    crate_name: String::from(self.crate_name),
                                    file: String::from(self.rel_path),
                                    line,
                                    kind,
                                    is_pub: record_pub,
                                    display_name,
                                    has_requires_clause,
                                    has_spec_clause,
                                    clauses: tokens
                                        .get(idx..scan.saturating_sub(1))
                                        .unwrap_or_default()
                                        .iter()
                                        .cloned()
                                        .collect::<proc_macro2::TokenStream>()
                                        .to_string(),
                                    in_spec_file: self.in_spec_file,
                                });
                            }

                            idx = scan;
                            is_pub = false;
                            is_spec = false;
                            is_proof = false;
                            skip_next_item = false;
                        }
                        "impl" => {
                            let (impl_ty, is_trait, body_idx) =
                                parse_impl_header(&tokens, idx.saturating_add(1));
                            if let Some(TokenTree::Group(body)) = tokens.get(body_idx)
                                && body.delimiter() == Delimiter::Brace
                            {
                                if !skip_next_item {
                                    self.scan_verus_tokens(
                                        body.stream(),
                                        impl_ty.as_deref(),
                                        is_trait,
                                    );
                                }
                                idx = body_idx.saturating_add(1);
                            } else {
                                idx = body_idx;
                            }
                            is_pub = false;
                            is_spec = false;
                            is_proof = false;
                            skip_next_item = false;
                        }
                        "mod" => {
                            // Inline `mod foo { ... }` vs external `mod foo;`.
                            let mut scan = idx.saturating_add(1);
                            while let Some(tok) = tokens.get(scan) {
                                match tok {
                                    TokenTree::Group(body)
                                        if body.delimiter() == Delimiter::Brace =>
                                    {
                                        if !skip_next_item {
                                            self.scan_verus_tokens(body.stream(), None, false);
                                        }
                                        scan = scan.saturating_add(1);
                                        break;
                                    }
                                    TokenTree::Punct(p) if p.as_char() == ';' => {
                                        scan = scan.saturating_add(1);
                                        break;
                                    }
                                    _ => scan = scan.saturating_add(1),
                                }
                            }
                            idx = scan;
                            is_pub = false;
                            is_spec = false;
                            is_proof = false;
                            skip_next_item = false;
                        }
                        _ => {
                            // Other items (`struct`, `enum`, `trait`, `const`, `use`, `type`, `static`):
                            // skip through their terminating `;` or `{ ... }`.
                            idx = skip_to_item_end(&tokens, idx.saturating_add(1));
                            is_pub = false;
                            is_spec = false;
                            is_proof = false;
                            skip_next_item = false;
                        }
                    }
                }
                _ => {
                    idx = idx.saturating_add(1);
                }
            }
        }
    }
}

fn attr_tokens_is_test_or_kani_cfg(tokens: &[TokenTree]) -> bool {
    let Some((ident, rest)) = extract_leading_path_last_ident(tokens) else {
        return false;
    };
    if ident == "test" {
        return true;
    }
    if ident == "cfg"
        && let Some(TokenTree::Group(g)) = rest.first()
        && g.delimiter() == Delimiter::Parenthesis
    {
        let inner: Vec<TokenTree> = g.stream().into_iter().collect();
        return cfg_predicate_requires_any_of(&inner, &["test", "kani"]);
    }
    false
}

/// Parses tokens following `impl` up to the opening `{ ... }` group.
/// Returns `(inherent_type_name, is_trait_impl, brace_token_index)`.
fn parse_impl_header(tokens: &[TokenTree], start: usize) -> (Option<String>, bool, usize) {
    let mut idx = start;
    // Skip optional impl generic parameters `<...>`.
    if matches!(tokens.get(idx), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        idx = skip_angle_brackets(tokens, idx);
    }

    let mut is_trait = false;
    let mut type_name: Option<String> = None;
    let mut after_for = false;
    let mut in_where = false;

    while let Some(tok) = tokens.get(idx) {
        match tok {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                return (type_name, is_trait, idx);
            }
            TokenTree::Punct(p) if p.as_char() == ';' => {
                return (type_name, is_trait, idx.saturating_add(1));
            }
            TokenTree::Punct(p) if p.as_char() == '<' => {
                idx = skip_angle_brackets(tokens, idx);
            }
            TokenTree::Ident(id) => {
                let s = id.to_string();
                if s == "for" {
                    is_trait = true;
                    after_for = true;
                    type_name = None;
                } else if s == "where" {
                    in_where = true;
                } else if !in_where && (!is_trait || after_for) {
                    type_name = Some(s);
                }
                idx = idx.saturating_add(1);
            }
            _ => {
                idx = idx.saturating_add(1);
            }
        }
    }

    (type_name, is_trait, idx)
}

fn skip_angle_brackets(tokens: &[TokenTree], start: usize) -> usize {
    let mut idx = start;
    let mut depth: usize = 0;
    while let Some(tok) = tokens.get(idx) {
        if let TokenTree::Punct(p) = tok {
            match p.as_char() {
                '<' => depth = depth.saturating_add(1),
                '>' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return idx.saturating_add(1);
                    }
                }
                _ => {}
            }
        }
        idx = idx.saturating_add(1);
    }
    idx
}

fn skip_to_item_end(tokens: &[TokenTree], start: usize) -> usize {
    let mut idx = start;
    while let Some(tok) = tokens.get(idx) {
        match tok {
            TokenTree::Punct(p) if p.as_char() == ';' => return idx.saturating_add(1),
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                return idx.saturating_add(1);
            }
            _ => idx = idx.saturating_add(1),
        }
    }
    idx
}

fn extract_type_base_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

impl<'ast> Visit<'ast> for VerusFileCollector<'_> {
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
        let prev_ty = self.current_impl_type.take();
        let prev_trait = self.in_trait_impl;
        let base_ty = extract_type_base_ident(&node.self_ty);
        if let Some((_, ref trait_path, _)) = node.trait_ {
            let trait_name = trait_path
                .segments
                .last()
                .map_or_else(|| String::from("Trait"), |s| s.ident.to_string());
            let ty_label = base_ty.unwrap_or_else(|| String::from("_"));
            self.current_impl_type = Some(format!("<{ty_label} as {trait_name}>"));
            self.in_trait_impl = true;
        } else {
            self.current_impl_type = base_ty;
            self.in_trait_impl = false;
        }
        visit::visit_item_impl(self, node);
        self.current_impl_type = prev_ty;
        self.in_trait_impl = prev_trait;
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        if self.skip_depth > 0 || has_positive_cfg_gate(&node.attrs, &["test", "kani"]) {
            return;
        }
        let is_pub = matches!(node.vis, Visibility::Public(_));
        if is_pub || self.forbid_private_fn_outside_verus {
            let name = node.sig.ident.to_string();
            let line = node.sig.fn_token.span.start().line;
            self.unverified_pub_fns.push(UnverifiedPubFn {
                file: String::from(self.rel_path),
                line,
                display_name: name,
                is_private_proved_ops_violation: !is_pub,
            });
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if self.skip_depth > 0 || has_positive_cfg_gate(&node.attrs, &["test", "kani"]) {
            return;
        }
        // In an L3 crate, `pub fn` inherent methods and trait impl methods outside
        // `verus! { ... }` are always rejected; when the crate depends on
        // `reins-proved-ops`, private `fn` helpers outside `verus!` are also
        // rejected (P3-G) so zero-check primitives can never be called unverified.
        let is_public_entry = self.in_trait_impl || matches!(node.vis, Visibility::Public(_));
        if is_public_entry || self.forbid_private_fn_outside_verus {
            let bare = node.sig.ident.to_string();
            let line = node.sig.fn_token.span.start().line;
            let display_name = match &self.current_impl_type {
                Some(ty) => format!("{ty}::{bare}"),
                None => bare,
            };
            self.unverified_pub_fns.push(UnverifiedPubFn {
                file: String::from(self.rel_path),
                line,
                display_name,
                is_private_proved_ops_violation: !is_public_entry,
            });
        }
    }

    fn visit_item_macro(&mut self, node: &'ast ItemMacro) {
        if self.skip_depth == 0
            && let Some(last) = node.mac.path.segments.last()
            && matches!(last.ident.to_string().as_str(), "verus" | "verus_")
        {
            self.scan_verus_tokens(node.mac.tokens.clone(), None, false);
        }
        visit::visit_item_macro(self, node);
    }
}

fn collect_member_src_files(root: &Path, member: &MemberInfo) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let Some(member_dir) = member.manifest_path.parent() else {
        return Ok(files);
    };
    collect_rs_files(&member_dir.join("src"), &mut files)?;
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

fn analyze_l3_member(
    root: &Path,
    cfg: &ReinsConfig,
    member: &MemberInfo,
) -> Result<(Vec<VerusItemRecord>, Vec<UnverifiedPubFn>), String> {
    let src_files = collect_member_src_files(root, member)?;
    let mut all_items = Vec::new();
    let mut all_unverified = Vec::new();

    for path in &src_files {
        let rel = normalize_rel_path(root, path).unwrap_or_else(|| path.display().to_string());
        let in_spec_file = cfg.is_spec_rs_file(&rel);
        let content = fs::read_to_string(path)
            .map_err(|err| format!("Failed to read `{}`: {err}", path.display()))?;
        let syntax = syn::parse_file(&content).map_err(|err| {
            format!(
                "Failed to parse `{}` for L3 Verus audit: {err}",
                path.display()
            )
        })?;
        let mut collector = VerusFileCollector {
            crate_name: &member.name,
            rel_path: &rel,
            in_spec_file,
            forbid_private_fn_outside_verus: member.depends_on_proved_ops,
            current_impl_type: None,
            in_trait_impl: false,
            skip_depth: 0,
            verus_items: Vec::new(),
            unverified_pub_fns: Vec::new(),
        };
        collector.visit_file(&syntax);
        all_items.extend(collector.verus_items);
        if !in_spec_file {
            all_unverified.extend(collector.unverified_pub_fns);
        }
    }

    Ok((all_items, all_unverified))
}

pub(crate) fn contracts(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
) -> Result<Vec<crate::specification::Contract>, String> {
    let mut out = Vec::new();
    for member in cfg.crates_for_l3_verus(ws) {
        let (items, _) = analyze_l3_member(&ws.root, cfg, member)?;
        for item in items
            .into_iter()
            .filter(|r| r.is_pub && r.kind == VerusFnKind::Exec)
        {
            out.push(crate::specification::Contract::new(
                item.lock_entry(),
                &item.clauses,
                "",
            ));
        }
    }
    Ok(out)
}

/// Collects a sorted, deterministic inventory of all Verus `spec fn`, `proof fn`,
/// and verified `pub fn` items across L3 workspace members for `reins.lock` v3 (`[verus]`).
pub(crate) fn collect_verus_items(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    for member in cfg.crates_for_l3_verus(ws) {
        let (items, _) = analyze_l3_member(&ws.root, cfg, member)?;
        for item in items {
            let track = match item.kind {
                VerusFnKind::Spec | VerusFnKind::Proof => true,
                VerusFnKind::Exec => item.is_pub,
            };
            if track {
                entries.push(item.lock_entry());
            }
        }
    }
    entries.sort();
    Ok(entries)
}

/// Runs the static L3 Verus coverage & opt-out guard across all crates declared
/// as `L3` in `.reins.toml`.
///
/// Executes on ALL platforms (Windows, macOS, Linux) with zero external tools:
/// - Rejects any non-`spec_*` `pub fn` declared outside `verus! { ... }` (P3-C).
/// - Enforces `[l3].min_verified_coverage` and `ensures`/`returns` specification
///   presence on every public `exec` function.
/// - Requires at least one `spec fn` so L3 crates prove against a real spec.
pub(crate) fn run_l3_verus_coverage_audit(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
) -> Result<(), String> {
    let l3_members = cfg.crates_for_l3_verus(ws);
    if l3_members.is_empty() {
        return Ok(());
    }

    println!(
        "[reins L3] Auditing Verus deductive spec & `verus!` coverage ({} L3 crate(s))...",
        l3_members.len()
    );

    let mut failures = Vec::new();

    for member in &l3_members {
        let (items, unverified_pub_fns) = analyze_l3_member(&ws.root, cfg, member)?;

        let spec_count = items.iter().filter(|i| i.kind == VerusFnKind::Spec).count();
        let proof_count = items
            .iter()
            .filter(|i| i.kind == VerusFnKind::Proof)
            .count();
        let verified_pub_execs: Vec<&VerusItemRecord> = items
            .iter()
            .filter(|i| i.kind == VerusFnKind::Exec && i.is_pub && !i.in_spec_file)
            .collect();

        let total_pub_execs = verified_pub_execs
            .len()
            .saturating_add(unverified_pub_fns.len());
        let mut covered: usize = 0;
        let mut missing_details = Vec::new();

        for u in &unverified_pub_fns {
            if u.is_private_proved_ops_violation {
                missing_details.push(format!(
                    "  - {}:{} (`{}` in `{}`): private `fn` declared OUTSIDE `verus! {{ ... }}` in an L3 crate depending on `reins-proved-ops` (P3-G)",
                    u.file, u.line, u.display_name, member.name
                ));
            } else {
                missing_details.push(format!(
                    "  - {}:{} (`{}` in `{}`): `pub fn` declared OUTSIDE `verus! {{ ... }}` (P3-C opt-out smuggling)",
                    u.file, u.line, u.display_name, member.name
                ));
            }
        }

        for pf in &verified_pub_execs {
            let spec_ok = !cfg.l3.require_pub_fn_specs || pf.has_spec_clause;
            let api_safe_ok = !cfg.l3.check_api_safety || !pf.has_requires_clause;
            if spec_ok && api_safe_ok {
                covered = covered.saturating_add(1);
            } else {
                if !spec_ok {
                    missing_details.push(format!(
                        "  - {}:{} (`{}` in `{}`): missing Verus `ensures` / `returns` specification clause",
                        pf.file, pf.line, pf.display_name, member.name
                    ));
                }
                if !api_safe_ok {
                    missing_details.push(format!(
                        "  - {}:{} (`{}` in `{}`): public API carries a `requires` precondition \
                         (unsafe for unverified Rust callers when `[l3].check_api_safety = true`; validate dynamically and return `Option`/`Result` instead)",
                        pf.file, pf.line, pf.display_name, member.name
                    ));
                }
            }
        }

        if spec_count == 0 {
            missing_details.push(format!(
                "  - `{}`: L3 crate contains 0 Verus `spec fn` definitions (must prove against a mathematical specification)",
                member.name
            ));
        }

        if total_pub_execs == 0 {
            missing_details.push(format!(
                "  - `{}`: L3 crate contains 0 verified `pub fn` items inside `verus! {{ ... }}`",
                member.name
            ));
        }

        let covered_u32 = u32::try_from(covered).unwrap_or(u32::MAX);
        let total_u32 = u32::try_from(total_pub_execs).unwrap_or(u32::MAX);
        let pct = if total_u32 > 0 {
            (f64::from(covered_u32) / f64::from(total_u32)) * 100.0
        } else {
            0.0
        };

        if pct < cfg.l3.min_verified_coverage || !missing_details.is_empty() {
            failures.push(format!(
                "Crate `{}` [L3]: Verus coverage {:.1}% ({covered}/{total_pub_execs}, required >= {:.1}%):\n{}",
                member.name,
                pct,
                cfg.l3.min_verified_coverage,
                missing_details.join("\n")
            ));
        } else {
            let unique_specs: BTreeSet<&str> = items
                .iter()
                .filter(|i| i.kind == VerusFnKind::Spec)
                .map(|i| i.display_name.as_str())
                .collect();
            println!(
                "  OK ({} [L3]: {covered}/{total_pub_execs} `pub fn` inside `verus!` with specs [{:.1}% >= {:.1}%], {} `spec fn`, {} `proof fn`)",
                member.name,
                pct,
                cfg.l3.min_verified_coverage,
                unique_specs.len(),
                proof_count
            );
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "L3 Verus deductive verification coverage gate FAILED (P3-C):\n{}",
            failures.join("\n")
        ));
    }

    Ok(())
}

/// Locates the `cargo-verus` binary:
/// 1. Explicit `CARGO_VERUS` environment variable.
/// 2. `cargo-verus` on `PATH`.
/// 3. Local development extract under `<workspace>/target/tools/verus/verus-*/cargo-verus(.exe)`.
pub(crate) fn find_cargo_verus_binary(root: &Path) -> Option<PathBuf> {
    if let Ok(explicit) = env::var("CARGO_VERUS")
        && !explicit.trim().is_empty()
    {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    let bin_name = if cfg!(windows) {
        "cargo-verus.exe"
    } else {
        "cargo-verus"
    };

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let local_tools = root.join("target").join("tools").join("verus");
    if let Ok(entries) = fs::read_dir(&local_tools) {
        let mut subdirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        for sub in subdirs {
            let candidate = sub.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Builds a sanitized `cargo-verus` command with external `RUSTFLAGS` removed
/// and the Verus binary directory prepended to `PATH` (so `cargo-verus` finds
/// its matching `verus` and `z3` binaries reliably).
fn verus_command(root: &Path, cargo_verus_bin: &Path) -> Command {
    let mut cmd = Command::new(cargo_verus_bin);
    cmd.current_dir(root)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_BUILD_RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS");

    for (key, _) in env::vars() {
        if key.starts_with("CARGO_TARGET_") && key.ends_with("_RUSTFLAGS") {
            cmd.env_remove(&key);
        }
    }

    if let Some(verus_dir) = cargo_verus_bin.parent() {
        let mut paths = vec![verus_dir.to_path_buf()];
        if let Some(existing) = env::var_os("PATH") {
            paths.extend(env::split_paths(&existing));
        }
        if let Ok(joined) = env::join_paths(paths) {
            cmd.env("PATH", joined);
        } else {
            let fallback: OsString = verus_dir.as_os_str().to_os_string();
            cmd.env("PATH", fallback);
        }
    }

    apply_fallback_tmp_if_needed(&mut cmd, root);

    cmd
}

/// Runs Verus deductive verification (`cargo verus verify --package <pkg> -- --no-cheating`)
/// across all `L3` crates declared in `.reins.toml`.
///
/// Enforces `--no-cheating` and never allows partial-verification bypass flags
/// (`--no-verify`, `--verify-function`). Public API safety (forbidding unchecked
/// public `requires` clauses) is enforced statically by [`run_l3_verus_coverage_audit`]
/// when `[l3].check_api_safety = true` (since Verus upstream's `-V check-api-safety`
/// currently flags `vstd::std_specs::vec::vec_index` in `vstd`).
pub(crate) fn run_verus_verification(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    println!(
        "[reins L3] Running Verus deductive verifier (`cargo verus verify -- --no-cheating`)..."
    );

    let l3_members = cfg.crates_for_l3_verus(ws);
    if l3_members.is_empty() {
        println!("  OK (no `L3` crates declared in `.reins.toml`)");
        return Ok(());
    }

    let Some(cargo_verus_bin) = find_cargo_verus_binary(&ws.root) else {
        return Err(String::from(
            "Verus requested, but `cargo-verus` was not found on `PATH` (or in `CARGO_VERUS`).\n\
             Download the official prebuilt Verus release for Windows/macOS/Linux from:\n\
               https://github.com/verus-lang/verus/releases\n\
             Extract it and add its folder (containing `cargo-verus`, `verus`, and `z3`) to `PATH`.",
        ));
    };

    for member in &l3_members {
        let args: &[&str] = &[
            "verus",
            "verify",
            "--package",
            &member.name,
            "--fwd-verus-args-to",
            "roots",
            "--",
            "--no-cheating",
        ];

        println!(
            "  Verifying `{}` [L3] via `{}` (`{}`)...",
            member.name,
            cargo_verus_bin.display(),
            args.join(" ")
        );

        // Keep vstd reusable but never mistake Cargo's "Fresh" for a proof.
        let cache = ws.root.join("target/reins-verify-build");
        let tmp = ws.root.join("target/reins-verus-tmp");
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        if cache.join("CACHEDIR.TAG").is_file() {
            let clean = crate::config::cargo_command(&ws.root)
                .args(["clean", "--package", &member.name, "--target-dir"])
                .arg(&cache)
                .status()
                .map_err(|e| e.to_string())?;
            if !clean.success() {
                return Err("Cannot prepare isolated verifier build".into());
            }
        }
        let mut command = verus_command(&ws.root, &cargo_verus_bin);
        if cfg!(windows) {
            command.env("TMP", &tmp).env("TEMP", &tmp);
        }
        let output = command
            .args(args)
            .env("CARGO_TARGET_DIR", cache)
            .output()
            .map_err(|e| format!("Failed to run Verus: {e}"))?;
        let status = output.status;
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        println!("{log}");
        if status.success() {
            let count = crate::acceptance::proof_count("verus", &log).unwrap_or_default();
            if count == 0 {
                return Err(format!(
                    "incomplete {}: missing Verus proof evidence",
                    member.name
                ));
            }
            println!("  OK (Verus package {}: {count} verified)", member.name);
        }
        if !status.success() {
            return Err(format!(
                "Verus deductive verification FAILED for `{}` with exit status {status}",
                member.name
            ));
        }
    }

    println!(
        "  OK (Verus deductive proofs passed under `--no-cheating` for {} L3 crate(s))",
        l3_members.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_unverified_pub_fn_outside_verus_and_missing_ensures() {
        let tmp = crate::config::create_test_temp_dir("reins-l3-test");
        let src_dir = tmp.join("src");
        fs::create_dir_all(&src_dir).expect("create src");
        fs::write(
            src_dir.join("lib.rs"),
            r#"
            verus! {
                pub open spec fn f_spec(x: int) -> int { x + 1 }

                pub fn proved_fn(x: u8) -> (r: u16)
                    ensures r == f_spec(x as int),
                {
                    (x as u16) + 1
                }

                pub fn missing_spec_fn(x: u8) -> u8 {
                    x
                }
            }

            pub fn sneaky_outside_verus(x: u8) -> u8 {
                x
            }

            #[cfg(not(test))]
            pub fn sneaky_not_test_outside_verus(x: u8) -> u8 {
                x
            }

            pub trait SneakyTrait {
                fn unverified_trait_method(&self, x: u8) -> u8;
            }
            pub struct SneakyStruct;
            impl SneakyTrait for SneakyStruct {
                fn unverified_trait_method(&self, x: u8) -> u8 {
                    x
                }
            }
            "#,
        )
        .expect("write lib.rs");

        let ws = WorkspaceInfo {
            root: tmp.clone(),
            is_workspace: false,
            members: vec![MemberInfo {
                name: String::from("kernel"),
                manifest_path: tmp.join("Cargo.toml"),
                rel_manifest_path: String::from("Cargo.toml"),
                member_rel_dir: String::new(),
                is_untested_proc_macro: false,
                depends_on_proved_ops: false,
                src_dirs: vec![String::from("src")],
                extra_rs_files: vec![],
            }],
        };

        fs::write(tmp.join(".reins.toml"), "[levels]\nkernel = \"L3\"\n").expect("write cfg");
        let cfg = ReinsConfig::load(&ws).expect("load cfg");

        let err = run_l3_verus_coverage_audit(&ws, &cfg)
            .expect_err("unverified pub fn outside verus! and missing ensures must fail");
        assert!(err.contains("sneaky_outside_verus"), "err: {err}");
        assert!(err.contains("sneaky_not_test_outside_verus"), "err: {err}");
        assert!(err.contains("unverified_trait_method"), "err: {err}");
        assert!(err.contains("missing_spec_fn"), "err: {err}");
        assert!(err.contains("P3-C"), "err: {err}");

        fs::remove_dir_all(&tmp).expect("cleanup");
    }

    #[test]
    fn collects_deterministic_verus_items_for_lockfile() {
        let tmp = crate::config::create_test_temp_dir("reins-l3-inv-test");
        let src_dir = tmp.join("src");
        fs::create_dir_all(&src_dir).expect("create src");
        fs::write(
            src_dir.join("lib.rs"),
            r#"
            verus! {
                pub open spec fn decode_spec(x: int) -> int { x }
                pub proof fn lemma_id(x: int) ensures decode_spec(x) == x {}
                pub fn decode_verified(x: u8) -> (r: u8)
                    ensures r == x,
                {
                    x
                }
                pub(crate) fn internal_helper(x: u8) -> u8 { x }
            }
            "#,
        )
        .expect("write lib.rs");

        let ws = WorkspaceInfo {
            root: tmp.clone(),
            is_workspace: false,
            members: vec![MemberInfo {
                name: String::from("kernel"),
                manifest_path: tmp.join("Cargo.toml"),
                rel_manifest_path: String::from("Cargo.toml"),
                member_rel_dir: String::new(),
                is_untested_proc_macro: false,
                depends_on_proved_ops: false,
                src_dirs: vec![String::from("src")],
                extra_rs_files: vec![],
            }],
        };
        fs::write(tmp.join(".reins.toml"), "[levels]\nkernel = \"L3\"\n").expect("write cfg");
        let cfg = ReinsConfig::load(&ws).expect("load cfg");

        run_l3_verus_coverage_audit(&ws, &cfg).expect("clean L3 crate should pass");
        let items = collect_verus_items(&ws, &cfg).expect("collect items");
        assert_eq!(
            items,
            vec![
                "kernel::exec::decode_verified",
                "kernel::proof::lemma_id",
                "kernel::spec::decode_spec",
            ]
        );

        // Public API with `requires` must fail when `check_api_safety = true`.
        fs::write(
            src_dir.join("lib.rs"),
            r#"
            verus! {
                pub open spec fn s(x: int) -> int { x }
                pub fn unsafe_boundary(x: u8) -> (r: u8)
                    requires x > 0,
                    ensures r == x,
                {
                    x
                }
            }
            "#,
        )
        .expect("write unsafe api");
        let err = run_l3_verus_coverage_audit(&ws, &cfg)
            .expect_err("public API with requires must fail check_api_safety");
        assert!(err.contains("check_api_safety"), "err: {err}");

        // Private fn outside `verus!` in an L3 crate depending on `reins-proved-ops` must fail (P3-G).
        let ws_proved = WorkspaceInfo {
            root: tmp.clone(),
            is_workspace: false,
            members: vec![MemberInfo {
                name: String::from("kernel"),
                manifest_path: tmp.join("Cargo.toml"),
                rel_manifest_path: String::from("Cargo.toml"),
                member_rel_dir: String::new(),
                is_untested_proc_macro: false,
                depends_on_proved_ops: true,
                src_dirs: vec![String::from("src")],
                extra_rs_files: vec![],
            }],
        };
        fs::write(
            src_dir.join("lib.rs"),
            r#"
            fn unverified_private_helper(s: &[u8]) -> u8 { 0 }
            verus! {
                pub open spec fn s(x: int) -> int { x }
                pub fn ok_fn(x: u8) -> (r: u8)
                    ensures r == x,
                {
                    x
                }
            }
            "#,
        )
        .expect("write private fn outside verus");
        let err = run_l3_verus_coverage_audit(&ws_proved, &cfg)
            .expect_err("private fn outside verus! with reins-proved-ops must fail P3-G");
        assert!(err.contains("P3-G"), "err: {err}");
        assert!(err.contains("unverified_private_helper"), "err: {err}");

        fs::remove_dir_all(&tmp).expect("cleanup");
    }
}
