---
name: rust-rattle-reins
description: Write, optimize, and verify standard Rust code under tiered L0–L2 assurance (`forbid` lints, AST anti-cheating audit, SHA-256 & Kani-harness locks, Kani native function contracts, Bolero property testing, coverage & mutation gates).
license: Apache-2.0
---

# Writing High-Performance, Governed Rust with `rust-rattle-reins`

This skill adapts the AI-driven engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0) to **100% standard, cross-platform Rust / Cargo** (Windows, macOS, Linux; x86-64 and ARM64, Rust 1.88+).

The core idea: **combine hardened compile-time guardrails (L0), differential/coverage/mutation testing (L1), and Kani native function-contract proofs (L2)** while anchoring trust in protected CI + `CODEOWNERS` + `reins.lock`.

## Tiered Assurance Levels (`.reins.toml` `[levels]`)

- **L0 (Guardrail — default)**: 30 `forbid` lints, `clippy.toml`, `syn` AST anti-cheating audit, member lint-inheritance & rustflags guard, `reins.lock`, `--include-ignored` tests.
- **L1 (Tested)**: L0 + Plain Oracle / Bolero property tests + `cargo-llvm-cov` line/region coverage thresholds + `cargo-mutants` mutation kill-score gate.
- **L2 (Bounded-Proved)**: L1 + `#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]` on every non-`spec_*` `pub fn`, backed by `#[kani::proof_for_contract(...)]` harnesses verified via `cargo kani -Z function-contracts` in CI.

## The Verification Loop

Follow this loop on every task:

1. **Understand the Spec First.** Read the module's Plain Oracle (`src/spec_*.rs`) and protected specification tests (`tests/spec_*.rs`). If implementing a new feature, write a tiny, obviously-correct Plain Oracle first and get human sign-off.
2. **Implement or Optimize under the Reins.** Write clean, idiomatic Safe Rust in `src/` using slice combinators (`as_chunks`, `chunks`, `split_at_checked`, `get`), checked/saturating arithmetic, invariant newtypes (`reins_contracts`), loop `invariant!`, and `#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]` attribute contracts.
3. **Run the Supervisor Gate:**
   ```sh
   cargo reins verify
   ```
   This cross-platform command executes:
   - `1/6` AST anti-cheating source audit via `syn` (`#[allow]`, `#[expect]`, `#[ignore]`, `cfg_attr`, always-false `cfg(any())`/`cfg(false)`, `todo!`, `unimplemented!`, `dbg!`, `#[path = ".."]`, and L2 Kani divergence / `kani::assume` / `#[kani::should_panic]` guards)
   - `2/6` Manifest lint-inheritance & ancestor `.cargo/config` rustflags guard (`[lints] workspace = true`, no `--cap-lints`)
   - `3/6` Protected-file SHA-256 lock (`reins.lock`) & fail-closed Git tamper guard (`git status` + optional `--base <ref>`)
   - `L2` Static per-`pub fn` contract & `#[kani::proof_for_contract]` coverage audit for all `L2+` crates
   - `4/6` Formatting check (`cargo fmt --all -- --check`)
   - `5/6` Hard compile-time `forbid` gate (`cargo clippy --workspace --all-targets -- -D warnings`, with sanitized `CARGO_ENCODED_RUSTFLAGS=""`)
   - `6/6` Unit, integration (incl. Bolero), doc, and Plain-vs-Fast differential tests (`-- --include-ignored`) + test & Kani harness inventory verification against `reins.lock`
4. **Fix Root Causes, Never Symptoms.** Read compiler/Clippy diagnostics and consult [references/lint-cheatsheet.md](references/lint-cheatsheet.md). Never attempt to silence or bypass a rule.
5. **Run L1 / L2 Deep Verifiers:**
   - Source line/region coverage (audits silent fallback branches): `cargo reins coverage`
   - Mutation testing (plants bugs to test spec/oracle strength): `cargo reins mutants`
   - Memory UB check: `cargo reins verify --miri`
   - Kani function-contract proofs (Linux/macOS/WSL2): `cargo reins kani` (or `cargo reins verify --kani`)
6. **Done Condition:** `cargo reins verify` exits `0` with zero warnings, zero unauthorized edits to protected files, and all required L1/L2 CI checks pass.

## Core Design Patterns (Adapted from Rattle)

### 1. Plain Oracle + Fast Implementation
Never optimize in the dark. Keep a tiny, unoptimized, obviously-correct reference implementation (`spec_*.rs`) alongside your optimized code (`fast_*.rs`), and assert exact equivalence across structured, Bolero property-tested, and Kani-proved inputs (including error cases!).

### 2. Heuristics vs. Narrow Validator Split
Inspired by `anthropics/rattle/examples/zlib` and `examples/ray_tracer`:
- Put complex performance heuristics (hash tables, match finders, partitioning, caching, scheduling) in an untrusted layer that only emits **proposals**.
- Route all state commits through a **tiny, narrow validator** that verifies each proposal against ground-truth invariants (or falls back to a safe slow path).

### 3. Type-Level Invariants & Typestate
- Validate once at the API boundary into an invariant-carrying type (`NonEmptySlice`, `BoundedUsize`, or custom newtypes with private fields).
- Encode multi-step lifecycle protocols as typestates (`FrameBuilder<Open>` -> `FrameBuilder<Sealed>`) so misuse fails at compile time.
- Use `compile_assert!` (`const { assert!(...) }`) for layout and constant relationships.

### 4. Sound Function Contracts (`#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]`)
Prefer attribute contracts over deprecated statement macros:
```rust
use reins_contracts::reins;

#[reins::requires(idx < buf.len())]
#[reins::ensures(|ret| *ret <= buf.len())]
pub fn foo(buf: &[u8], idx: usize) -> usize { /* ... */ }
```
- Under `#[cfg(kani)]`: expands to `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`), asserted at call sites and verified modularly via `#[kani::proof_for_contract]` & `#[kani::stub_verified]`.
- In debug/test builds: checked on entry and on every exit path (including early `return`, `?`, and `old(...)` snapshots) via `debug_assert!`.
- In release builds: zero runtime overhead.
- Eliminate unreachable silent fallback branches (`else { return; }`) using slice combinators (`chunks`, `as_chunks`, iterators) and verify with `cargo reins coverage` & `cargo reins mutants`.

## Hard Prohibitions (Anti-Cheating)

- **NEVER** modify `Cargo.toml` (root or member), `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `**/build.rs`, or `.github/` to silence failures.
- **NEVER** edit `spec_*.rs` or `tests/spec_*.rs` to weaken a specification so buggy code passes.
- **NEVER** run `cargo reins lock` or pass `--allow-spec-edit` unless explicitly instructed by the human maintainer.
- **NEVER** insert `#[allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `#[path = "../..."]`, `#[cfg(kani)]` divergence inside `src/` function bodies, `kani::assume(...)` inside `src/` bodies, `kani::assume(false)`, `#[kani::should_panic]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `std::process::exit()`, `std::process::abort()`, or `todo!()` inside governed non-test code.
- If a specification appears genuinely contradictory or underspecified, **stop and report the exact conflict to the human** instead of altering the spec yourself.

## Reference Guides

- [references/workflow.md](references/workflow.md) — Step-by-step guide to optimizing Rust code under a fixed spec.
- [references/lint-cheatsheet.md](references/lint-cheatsheet.md) — Exact idiomatic replacements for every `forbid` lint.
