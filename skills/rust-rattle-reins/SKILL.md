---
name: rust-rattle-reins
description: Write, optimize, and verify standard Rust code under tiered L0–L3 assurance (`forbid` lints, AST anti-cheating audit, SHA-256 & Kani/Verus inventory locks, Kani native function contracts, Bolero property testing, coverage & mutation gates, and Verus unbounded deductive proofs).
license: Apache-2.0
---

> **Local workflow** — Start with [local delivery](references/local-delivery.md).
> Use `cargo reins check` during development. Formal verification runs Release tests and all declared proof gates.
> Historical zero-check names describe optimization goals. Confirm generated code on each target.

# Writing High-Performance, Governed Rust with `rust-rattle-reins`

This skill adapts the AI-driven engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0) to **100% standard, cross-platform Rust / Cargo** (Windows, macOS, Linux; x86-64 and ARM64, Rust 1.88+).

The core idea: **combine hardened compile-time guardrails (L0), differential/coverage/mutation testing (L1), Kani native function-contract bounded proofs (L2), and Verus unbounded deductive proofs (L3)** while anchoring trust in protected CI + `CODEOWNERS` + `reins.lock`.

## Tiered Assurance Levels (`.reins.toml` `[levels]`)

- **L0 (Guardrail — default)**: 30 `forbid` lints, `clippy.toml`, `syn` AST anti-cheating audit, member lint-inheritance & rustflags guard, `reins.lock` v3, `--include-ignored` tests.
- **L1 (Tested)**: L0 + Plain Oracle / Bolero property tests + `cargo-llvm-cov` line/region coverage thresholds + `cargo-mutants` mutation kill-score gate.
- **L2 (Bounded-Proved)**: L1 + `#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]` on every non-`spec_*` `pub fn`, backed by `#[kani::proof_for_contract(...)]` harnesses verified via `cargo kani -Z function-contracts` in CI.
- **L3 (Deductively Proved — Verus)**: L1 + unbounded mathematical functional correctness proofs inside `verus! { ... }` against protected `spec_*.rs` `spec fn` specifications, verified via `cargo reins verus` (`cargo verus verify -- --no-cheating`), with zero `assume`/`admit`/`external_body`/`#[verus::trusted]` holes and static API safety enforcement (`check_api_safety = true`).
- **L3+ (Proved Zero-Check Execution via `reins-proved-ops`)**: Inside an L3 crate (`unsafe_code = "forbid"` still enforced!), lower Z3-proved bounds, capacity, and `cmov` invariants through the locked TCB crate `reins-proved-ops` (`slice_get_unchecked`, `slice_read_u32/u64_le_unchecked`, `proved_assume`, `proved_select_unpredictable`, `ProvedBuf<T>`) to reach `0` `panic_bounds_check` instructions in Release assembly while keeping every `fn` (public & private) inside `verus! { ... }` (`P3-G`).

For full setup templates (`.reins.toml`, per-tier `Cargo.toml`, CI workflow, and all `reins-proved-ops` zero-check patterns), read [references/l0-l3-setup-and-zero-check.md](references/l0-l3-setup-and-zero-check.md).

## The Verification Loop

Follow this loop on every task:

1. **Understand the Spec First.** Read the module's Plain Oracle (`src/spec_*.rs`) and protected specification tests (`tests/spec_*.rs`). If implementing a new feature, write a tiny, obviously-correct Plain Oracle (or Verus `spec fn` for L3 kernels) first and get human sign-off.
2. **Implement or Optimize under the Reins.** Write clean, idiomatic Safe Rust in `src/` using slice combinators (`as_chunks`, `chunks`, `split_at_checked`, `get`), checked/saturating arithmetic, invariant newtypes (`reins_contracts`), loop `invariant!`, `#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]` (L2), or Verus `verus! { ... }` with `ensures`, `invariant`, `decreases`, and `proof fn` lemmas (L3).
3. **Run the Supervisor Gate:**
   ```sh
   cargo reins verify
   ```
   This cross-platform command executes:
   - `1/6` AST anti-cheating source audit via `syn` (`#[allow]`, `#[expect]`, `#[ignore]`, `cfg_attr`, always-false `cfg(any())`/`cfg(false)`, `todo!`, `unimplemented!`, `dbg!`, `#[path = ".."]`, L2 Kani divergence / `kani::assume` / `#[kani::should_panic]` guards, and L3 Verus `#[cfg(verus_only)]` divergence / `assume` / `admit` / `axiom fn` / `#[verifier::external*]` / `#[verus::trusted]` guards)
   - `2/6` Manifest lint-inheritance, L3 `[package.metadata.verus] verify = true` & ancestor `.cargo/config` rustflags guard
   - `3/6` Protected-file SHA-256 lock (`reins.lock` v3) & fail-closed Git tamper guard (`git status` + optional `--base <ref>`)
   - `L2` Static per-`pub fn` contract & `#[kani::proof_for_contract]` coverage audit for `L2` crates
   - `L3` Static `verus!`, `ensures`/`returns`, and public API-safety coverage audit for `L3` crates
   - `4/6` Formatting check (`cargo fmt --all -- --check`)
   - `5/6` Hard compile-time `forbid` gate (`cargo clippy --workspace --all-targets -- -D warnings`, with sanitized `CARGO_ENCODED_RUSTFLAGS=""`)
   - `6/6` Unit, integration (incl. Bolero), doc, and Plain-vs-Fast differential tests (`-- --include-ignored`) + test, Kani harness, and Verus L3 item inventory verification against `reins.lock`
4. **Fix Root Causes, Never Symptoms.** Read compiler/Clippy/Verus diagnostics and consult [references/lint-cheatsheet.md](references/lint-cheatsheet.md). Never attempt to silence or bypass a rule.
5. **Run L1 / L2 / L3 Deep Verifiers:**
   - Source line/region coverage (audits silent fallback branches): `cargo reins coverage`
   - Mutation testing (plants bugs to test spec/oracle strength): `cargo reins mutants`
   - Memory UB check: `cargo reins verify --miri`
   - Kani function-contract proofs (Linux/macOS/WSL2): `cargo reins kani` (or `cargo reins verify --kani`)
   - Verus unbounded deductive proofs (Windows/macOS/Linux): `cargo reins verus` (or `cargo reins verify --verus`)
6. **Done Condition:** `cargo reins verify` exits `0` with zero warnings, zero unauthorized edits to protected files, and all required L1/L2/L3 CI checks pass.

## Core Design Patterns (Adapted from Rattle)

### 1. Plain Oracle + Fast Implementation (L1–L3)
Never optimize in the dark. Keep a tiny, unoptimized, obviously-correct reference implementation (`spec_*.rs`) alongside your optimized code (`fast_*.rs` or L3 Verus kernel), and verify exact equivalence across differential tests, Kani contracts, and/or Verus `spec fn` proofs (including all error cases!).

### 2. Heuristics vs. Narrow Validator Split
Inspired by `anthropics/rattle/examples/zlib` and `examples/ray_tracer`:
- Put complex performance heuristics (hash tables, match finders, partitioning, caching, scheduling) in an untrusted layer that only emits **proposals** (zero functional correctness obligation).
- Route all state commits through a **tiny, narrow validator** that verifies each proposal against ground-truth invariants (in L3 Verus, carrying a ghost invariant proving `decode_spec(out@) == Ok(input@[..pos])`).

### 3. Type-Level Invariants & Typestate
- Validate once at the API boundary into an invariant-carrying type (`NonEmptySlice`, `BoundedUsize`, or custom newtypes with private fields).
- Encode multi-step lifecycle protocols as typestates (`FrameBuilder<Open>` -> `FrameBuilder<Sealed>`) so misuse fails at compile time.
- Use `compile_assert!` (`const { assert!(...) }`) for layout and constant relationships.

### 4. Sound Function Contracts (L2 Kani) & Deductive Proofs (L3 Verus)
- **L2 crates**: prefer attribute contracts (`#[reins::requires]`, `#[reins::ensures]`, `#[reins::modifies]`):
  - Under `#[cfg(kani)]`: expands to `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`), verified modularly via `#[kani::proof_for_contract]` & `#[kani::stub_verified]`.
  - In debug/test builds: checked on entry and on every exit path via `debug_assert!`.
  - In release builds: zero runtime overhead.
- **L3 kernel crates**: isolate small critical kernels (a few hundred to a few thousand lines) into dedicated Verus crates (`[package.metadata.verus] verify = true`), write mathematical `spec fn`s in protected `spec_*.rs`, prove `exec` functions with `ensures`, `invariant`, `decreases`, and `proof fn` lemmas under `--no-cheating`, and expose clean precondition-free safe Rust APIs to the rest of the Cargo workspace. For extreme Rattle-grade zero-bounds-check speed while keeping `unsafe_code = "forbid"` in the kernel crate, lower Z3-proved bounds/capacity invariants exclusively through the human-audited `reins-proved-ops` TCB primitives inside `verus! { ... }` (`P3-G`).

## Hard Prohibitions (Anti-Cheating)

- **NEVER** modify `Cargo.toml` (root or member), `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `**/build.rs`, `crates/reins-proved-ops/`, or `.github/` to silence failures.
- **NEVER** edit `spec_*.rs` or `tests/spec_*.rs` to weaken a specification so buggy code passes.
- **NEVER** run `cargo reins lock` or pass `--allow-spec-edit` unless explicitly instructed by the human maintainer.
- **NEVER** insert `#[allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `#[path = "../..."]`, `include!("../...")`, `#[cfg(kani)]` divergence inside `src/` function bodies, `kani::assume(...)` inside `src/` bodies, `kani::assume(false)`, `#[kani::should_panic]`, `#[cfg(verus_only)]` on non-`use` items, `#[cfg(verus_keep_ghost*)]`, `use ...::verus as ...`, Verus `assume(...)`/`admit()`/`axiom fn`/`assume_specification`/`#[verifier::external*]`/`#[verus::trusted]` in governed non-spec `src/`, `reins-proved-ops` calls in non-L3 crates or outside `verus! { ... }` (`P3-G`), `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `std::process::exit()`, `std::process::abort()`, or `todo!()` inside governed non-test code.
- **NEVER** use L2 bounded Kani proofs to justify unchecked indexing or `reins-proved-ops` — only L3 unbounded Verus proofs (`--no-cheating`) may eliminate runtime bounds checks.
- If a specification appears genuinely contradictory or underspecified, **stop and report the exact conflict to the human** instead of altering the spec yourself.

## Reference Guides

- [references/l0-l3-setup-and-zero-check.md](references/l0-l3-setup-and-zero-check.md) — Complete library usage, L0–L3 `.reins.toml`/`Cargo.toml`/CI configuration, and L3+ `reins-proved-ops` zero-check acceleration patterns.
- [references/workflow.md](references/workflow.md) — Step-by-step guide to optimizing Rust code under a fixed spec.
- [references/lint-cheatsheet.md](references/lint-cheatsheet.md) — Exact idiomatic replacements for every `forbid` lint.
