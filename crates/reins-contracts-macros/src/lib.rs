//! Procedural attribute macros for `reins-contracts`.
//!
//! Provides `#[requires(...)]`, `#[ensures(|ret| ...)]`, and `#[modifies(...)]`
//! with syntax aligned to Kani's native function contracts
//! (`-Z function-contracts`) and Rust's experimental `core::contracts`:
//!
//! - Under `#[cfg(kani)]`: expands directly to `#[kani::requires(...)]`,
//!   `#[kani::ensures(...)]`, and `#[kani::modifies(...)]`, leaving the
//!   function body untouched so Kani verifies preconditions at call sites and
//!   postconditions modularly via `#[kani::proof_for_contract]` and
//!   `#[kani::stub_verified]`.
//! - Under `#[cfg(all(not(kani), debug_assertions))]`: checks preconditions at
//!   function entry and postconditions at every exit path (including early
//!   `return` and `?`) via `debug_assert!`, supporting `old(...)` snapshots.
//! - Under `#[cfg(all(not(kani), not(debug_assertions)))]` (release builds):
//!   zero runtime overhead, preserving the original function body verbatim.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Expr, ExprCall, ExprClosure, Ident, ImplItemFn, Stmt, Token, parse_macro_input, parse_quote,
};

/// Rewrites every `old(<expr>)` call inside a postcondition closure into a
/// pre-captured local variable `__reins_old_N` for debug/test execution.
struct OldExprExtractor {
    bindings: Vec<Stmt>,
    next_id: usize,
}

impl OldExprExtractor {
    const fn new() -> Self {
        Self {
            bindings: Vec::new(),
            next_id: 0,
        }
    }
}

impl VisitMut for OldExprExtractor {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if let Expr::Call(ExprCall { func, args, .. }) = expr
            && let Expr::Path(expr_path) = func.as_ref()
            && expr_path.qself.is_none()
            && expr_path.path.is_ident("old")
            && args.len() == 1
            && let Some(inner_arg) = args.first()
        {
            let mut captured_arg = inner_arg.clone();
            // Support nested expressions inside `old(...)`.
            self.visit_expr_mut(&mut captured_arg);

            let ident = Ident::new(&format!("__reins_old_{}", self.next_id), Span::call_site());
            self.next_id = self.next_id.saturating_add(1);
            let binding: Stmt = parse_quote! {
                let #ident = (#captured_arg);
            };
            self.bindings.push(binding);
            *expr = parse_quote! { #ident };
            return;
        }
        visit_mut::visit_expr_mut(self, expr);
    }
}

/// Declares a function precondition (`#[requires(cond)]`).
///
/// - Under `#[cfg(kani)]`: expands to `#[kani::requires(cond)]`.
/// - In debug/test builds: asserts `cond` at function entry via `debug_assert!`.
/// - In release builds (without Kani): compiles away to zero instructions while
///   still type-checking `cond` on non-`const` functions.
#[proc_macro_attribute]
pub fn requires(attr: TokenStream, item: TokenStream) -> TokenStream {
    let cond = parse_macro_input!(attr as Expr);
    let mut func = parse_macro_input!(item as ImplItemFn);

    let cond_str = quote!(#cond).to_string();
    let msg = format!("contract precondition violated: {cond_str}")
        .replace('{', "{{")
        .replace('}', "}}");

    let kani_attr: syn::Attribute = parse_quote! {
        #[cfg_attr(kani, kani::requires(#cond))]
    };
    func.attrs.push(kani_attr);

    let orig_stmts = &func.block.stmts;
    let is_const = func.sig.constness.is_some();

    let new_block: syn::Block = if is_const {
        parse_quote! {{
            #[cfg(all(not(kani), debug_assertions))]
            {
                ::core::debug_assert!(#cond, #msg);
            }
            #(#orig_stmts)*
        }}
    } else {
        parse_quote! {{
            #[cfg(all(not(kani), debug_assertions))]
            {
                ::core::debug_assert!(#cond, #msg);
            }
            #[cfg(all(not(kani), not(debug_assertions)))]
            {
                ::reins_contracts::__typecheck_cond(|| #cond);
            }
            #(#orig_stmts)*
        }}
    };

    func.block = new_block;
    TokenStream::from(quote!(#func))
}

/// Declares a function postcondition (`#[ensures(|result| cond)]`).
///
/// The closure receives a shared reference (`&RetType`) to the return value,
/// matching both Kani's `#[kani::ensures(|result| ...)]` and Rust's
/// experimental `core::contracts::ensures`.
///
/// Supports `old(expr)` to snapshot pre-call state in both Kani and debug/test
/// runs.
///
/// - Under `#[cfg(kani)]`: expands to `#[kani::ensures(|result| cond)]` on the
///   untouched original function body.
/// - In debug/test builds: checks the postcondition on every return path
///   (including early `return` and `?`) via `debug_assert!`.
/// - In release builds (without Kani): zero overhead; original body runs verbatim.
#[proc_macro_attribute]
pub fn ensures(attr: TokenStream, item: TokenStream) -> TokenStream {
    let closure = parse_macro_input!(attr as ExprClosure);
    let mut func = parse_macro_input!(item as ImplItemFn);

    if closure.inputs.len() != 1 {
        let err = syn::Error::new_spanned(
            &closure.inputs,
            "`#[ensures(...)]` expects a closure taking one parameter (e.g. `#[ensures(|ret| *ret <= limit)]`)",
        );
        return TokenStream::from(err.to_compile_error());
    }

    let closure_str = quote!(#closure).to_string();
    let msg = format!("contract postcondition violated: {closure_str}")
        .replace('{', "{{")
        .replace('}', "}}");

    let kani_attr: syn::Attribute = parse_quote! {
        #[cfg_attr(kani, kani::ensures(#closure))]
    };
    func.attrs.push(kani_attr);

    let orig_block = &func.block;
    let is_const = func.sig.constness.is_some();

    let mut debug_closure = closure.clone();
    let mut extractor = OldExprExtractor::new();
    extractor.visit_expr_closure_mut(&mut debug_closure);
    let old_bindings = &extractor.bindings;

    let new_block: syn::Block = if is_const {
        // Closures cannot be invoked inside `const fn` on MSRV 1.88; in const
        // context Kani still enforces `#[kani::ensures(...)]` natively.
        parse_quote! { #orig_block }
    } else {
        parse_quote! {{
            #[cfg(all(not(kani), debug_assertions))]
            {
                #(#old_bindings)*
                let __reins_result = ::reins_contracts::__eval_body(|| #orig_block);
                ::core::debug_assert!(
                    ::reins_contracts::__check_ensures(&__reins_result, #debug_closure),
                    #msg
                );
                __reins_result
            }
            #[cfg(any(kani, not(debug_assertions)))]
            #orig_block
        }}
    };

    func.block = new_block;
    TokenStream::from(quote!(#func))
}

/// Declares a Kani frame condition (`#[modifies(place1, place2, ...)]`) listing
/// memory locations a function is permitted to mutate under
/// `cargo kani -Z function-contracts`.
///
/// - Under `#[cfg(kani)]`: expands to `#[kani::modifies(...)]`.
/// - Outside Kani (debug and release): zero-cost no-op.
#[proc_macro_attribute]
pub fn modifies(attr: TokenStream, item: TokenStream) -> TokenStream {
    let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
    let places = parse_macro_input!(attr with parser);

    if places.is_empty() {
        let err = syn::Error::new(
            Span::call_site(),
            "`#[modifies(...)]` requires at least one place expression (e.g. `#[modifies(self)]`)",
        );
        return TokenStream::from(err.to_compile_error());
    }

    let mut func = parse_macro_input!(item as ImplItemFn);
    let kani_attr: syn::Attribute = parse_quote! {
        #[cfg_attr(kani, kani::modifies(#places))]
    };
    func.attrs.push(kani_attr);

    TokenStream::from(quote!(#func))
}
