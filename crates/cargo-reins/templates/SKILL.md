---
name: rust-rattle-reins
description: Write, optimize, and verify standard Rust code under strict compile-time governance (`forbid` lints, AST anti-cheating audit, protected-file SHA-256 locks, executable contracts, and Plain Oracle differential testing).
license: Apache-2.0
---

# Writing High-Performance, Governed Rust with `rust-rattle-reins`

This skill adapts the AI-driven engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0) to **100% standard, cross-platform Rust / Cargo** (Windows, macOS, Linux; x86-64 and ARM64, Rust 1.88+).

The core idea: **push common runtime bugs (panics, out-of-bounds indexing, integer overflow, lossy casts, silent error dropping, illegal state transitions, and UB) into compile-time errors and automated oracle equivalence checks**, while anchoring trust in protected CI + `CODEOWNERS` + `reins.lock`.

## The Verification Loop

Follow this loop on every task:

1. **Understand the Spec First.** Read the module's Plain Oracle (`src/spec_*.rs`) and protected specification tests (`tests/spec_*.rs`). If implementing a new feature, write a tiny, obviously-correct Plain Oracle first and get human sign-off.
2. **Implement or Optimize under the Reins.** Write clean, idiomatic Safe Rust in `src/` using slice combinators (`as_chunks`, `split_at_checked`, `get`), checked/saturating arithmetic, invariant newtypes (`reins_contracts`), and `requires!` / `ensures!` / `invariant!` macros.
3. **Run the Supervisor Gate:**
   ```sh
   cargo reins verify
   ```
   This cross-platform command executes 6 gates:
   - `1/6` AST anti-cheating source audit via `syn` (`#[allow]`, `#[expect]`, `#[ignore]`, `cfg_attr`, always-false `cfg(any())`/`cfg(false)`, `todo!`, `unimplemented!`, `dbg!`)
   - `2/6` Manifest lint-inheritance & ancestor `.cargo/config` rustflags guard (`[lints] workspace = true`, no `--cap-lints`)
   - `3/6` Protected-file SHA-256 lock (`reins.lock`) & fail-closed Git tamper guard (`git status` + optional `--base <ref>`)
   - `4/6` Formatting check (`cargo fmt --all -- --check`)
   - `5/6` Hard compile-time `forbid` gate (`cargo clippy --workspace --all-targets -- -D warnings`, with sanitized `CARGO_ENCODED_RUSTFLAGS=""`)
   - `6/6` Unit, doc, and Plain-vs-Fast differential tests (`cargo test --all-targets -- --include-ignored` + test inventory verification against `reins.lock`)
4. **Fix Root Causes, Never Symptoms.** Read compiler/Clippy diagnostics and consult [references/lint-cheatsheet.md](references/lint-cheatsheet.md). Never attempt to silence or bypass a rule.
5. **Run Deep Verifiers When Available:**
   - Memory UB check: `cargo reins verify --miri`
   - Formal bounded model checking (Linux/macOS/WSL2): `cargo reins verify --kani`
6. **Done Condition:** `cargo reins verify` exits `0` with zero warnings and zero unauthorized edits to protected files.

## Core Design Patterns (Adapted from Rattle)

### 1. Plain Oracle + Fast Implementation
Never optimize in the dark. Keep a tiny, unoptimized, obviously-correct reference implementation (`spec_*.rs`) alongside your optimized code (`fast_*.rs`), and assert exact equivalence across thousands of structured and adversarial inputs (including error cases!).

### 2. Heuristics vs. Narrow Validator Split
Inspired by `anthropics/rattle/examples/zlib` and `examples/ray_tracer`:
- Put complex performance heuristics (hash tables, match finders, partitioning, caching, scheduling) in an untrusted layer that only emits **proposals**.
- Route all state commits through a **tiny, narrow validator** that verifies each proposal against the ground-truth invariants (or falls back to a safe slow path).
- Result: aggressive AI optimizations can only affect speed, never correctness.

### 3. Type-Level Invariants & Typestate
Instead of scattering runtime checks inside hot loops:
- Validate once at the API boundary into an invariant-carrying type (`NonEmptySlice`, `BoundedUsize`, or custom newtypes with private fields).
- Encode multi-step lifecycle protocols as typestates (`FrameBuilder<Open>` -> `FrameBuilder<Sealed>`) so misuse fails at compile time.
- Use `compile_assert!` (`const { assert!(...) }`) for layout and constant relationships.

### 4. Contracts & Honest Scope
Use `reins_contracts::{requires, ensures, invariant}`:
- In debug/test builds: checked via `debug_assert!`.
- In release builds: zero runtime overhead.
- Remember: L0 guardrails prevent panics and lint bypasses, but **"no panic" ≠ "correctness"**. Avoid hiding broken invariants behind silent fallback branches; always pair with thorough oracle differential tests.

## Hard Prohibitions (Anti-Cheating)

- **NEVER** modify `Cargo.toml` (root or member), `clippy.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `**/build.rs`, or `.github/` to silence failures.
- **NEVER** edit `spec_*.rs` or `tests/spec_*.rs` to weaken a specification so buggy code passes.
- **NEVER** run `cargo reins lock` or pass `--allow-spec-edit` unless explicitly instructed by the human maintainer.
- **NEVER** insert `#[allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `std::process::exit()`, `std::process::abort()`, or `todo!()` inside governed non-test code.
- If a specification appears genuinely contradictory or underspecified, **stop and report the exact conflict to the human** instead of altering the spec yourself.

## Reference Guides

- [references/workflow.md](references/workflow.md) — Step-by-step guide to optimizing Rust code under a fixed spec.
- [references/lint-cheatsheet.md](references/lint-cheatsheet.md) — Exact idiomatic replacements for every `forbid` lint.
