//! AST-based anti-cheating source auditor powered by `syn` + `proc-macro2`.
//!
//! Replaces fragile line-by-line string matching:
//! - Properly ignores `//` and nested `/* ... */` comments, raw strings `r#"..."#`,
//!   and character literals like `'"'`.
//! - Inspects every crate-level (`#![...]`) and item/stmt/expr (`#[...]`) attribute,
//!   including nested `#[cfg_attr(..., allow/expect/ignore)]`.
//! - Flags statically always-false `#[cfg(...)]` predicates (`any()`, `false`,
//!   `not(all())`, `not(true)`, `all(..., any())`) used to hide failing tests (E2).
//! - Inspects macro invocations (`todo!`, `unimplemented!`, `dbg!`) and recursively
//!   scans macro token streams so forbidden attributes/macros cannot be smuggled
//!   inside `macro_rules!`.

use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{Attribute, Macro, Meta};

use crate::config::{ReinsConfig, normalize_rel_path};

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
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
pub(crate) fn run_source_audit(root: &Path, cfg: &ReinsConfig) -> Result<(), String> {
    println!(
        "[reins 1/6] Auditing governed Rust AST ({}) for bypass attempts...",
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
        let file_violations = audit_rust_source(&rel, &content)?;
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
pub(crate) fn audit_rust_source(rel_path: &str, content: &str) -> Result<Vec<String>, String> {
    let syntax_tree = syn::parse_file(content).map_err(|err| {
        format!("Failed to parse `{rel_path}` as valid Rust (fail-closed): {err}")
    })?;

    let mut visitor = AuditVisitor {
        rel_path,
        violations: Vec::new(),
    };
    visitor.visit_file(&syntax_tree);
    Ok(visitor.violations)
}

struct AuditVisitor<'a> {
    rel_path: &'a str,
    violations: Vec<String>,
}

impl AuditVisitor<'_> {
    fn push_violation(&mut self, line: usize, detail: &str) {
        self.violations
            .push(format!("  - {}:{}: {detail}", self.rel_path, line));
    }

    fn inspect_attr_tokens(&mut self, line: usize, tokens: &[TokenTree], via_cfg_attr: bool) {
        let Some((ident, rest)) = extract_leading_path_last_ident(tokens) else {
            return;
        };

        let context = if via_cfg_attr {
            " (inside `cfg_attr`)"
        } else {
            ""
        };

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

        for nested_attr in attrs {
            if !nested_attr.is_empty() {
                self.inspect_attr_tokens(line, nested_attr, true);
            }
        }
    }

    fn scan_token_stream(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let mut idx: usize = 0;

        while let Some(tt) = tokens.get(idx) {
            match tt {
                TokenTree::Punct(p) if p.as_char() == '#' => {
                    let line = p.span().start().line;
                    // Match `#[...]` or `#![...]`.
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
                        self.inspect_attr_tokens(line, &inner, false);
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
                }
                TokenTree::Group(group) => {
                    self.scan_token_stream(group.stream());
                }
                _ => {}
            }
            idx = idx.saturating_add(1);
        }
    }
}

impl<'ast> Visit<'ast> for AuditVisitor<'_> {
    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        let line = attr.pound_token.span.start().line;
        if let Some(last_seg) = attr.path().segments.last() {
            let name = last_seg.ident.to_string();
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
                "cfg" => {
                    if let Meta::List(ref list) = attr.meta {
                        let inner: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
                        if eval_cfg_predicate(&inner) == Some(false) {
                            self.push_violation(
                                line,
                                "forbidden always-false `#[cfg(...)]` predicate -> Do not hide code or failing tests behind dead cfg.",
                            );
                        }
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
        if let Some(last_seg) = mac.path.segments.last() {
            let name = last_seg.ident.to_string();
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
                _ => {}
            }
        }

        // Also scan tokens inside macro definitions / invocations (prevents smuggling
        // `#[ignore]` or `todo!()` inside `macro_rules!`).
        self.scan_token_stream(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }
}

/// Splits a token slice at top-level `,` punctuation.
fn split_top_level_commas(tokens: &[TokenTree]) -> Vec<&[TokenTree]> {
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
fn extract_leading_path_last_ident(tokens: &[TokenTree]) -> Option<(String, &[TokenTree])> {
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
    fn ignores_block_comments_raw_strings_and_valid_cfgs() {
        let clean = r###"
            /*
             * Multi-line block comment mentioning #[allow(unused)], #[ignore],
             * #[cfg(any())], and todo!() — must NOT trigger false positives!
             /* nested block comment: #[cfg_attr(all(), ignore)] */
             */
            const RAW: &str = r#"#[allow(clippy::unwrap_used)] #[ignore] todo!()"#;
            const QUOTE: char = '"'; // #[ignore] in comment after char literal

            #[cfg(kani)]
            fn kani_only() {}

            #[cfg(all(not(kani), debug_assertions))]
            fn debug_only() {}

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
}
