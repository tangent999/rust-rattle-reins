---
name: rust-rattle-reins
description: Write, optimize, and verify standard Rust code under strict compile-time governance (`forbid` lints, executable contracts, Plain Oracle differential testing, and anti-cheating `cargo reins` supervision).
license: Apache-2.0
---

# Writing High-Performance, Governed Rust with `rust-rattle-reins`

This skill adapts the AI-driven formal engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0) to **100% standard, cross-platform Rust / Cargo** (Windows, macOS, Linux; x86-64 and ARM64).

## The Verification Loop

1. **Understand the Spec First.** Read any Plain Oracle (`src/spec_*.rs`) and protected specification tests (`tests/spec_*.rs`). For new features, write a tiny, obviously-correct Plain Oracle first.
2. **Implement or Optimize under the Reins.** Write clean, idiomatic Safe Rust using slice combinators (`chunks_exact`, `split_at_checked`, `get`), checked/saturating arithmetic, invariant newtypes, and typestates.
3. **Run the Supervisor Gate:**
   ```sh
   cargo reins verify
   ```
4. **Fix Root Causes, Never Symptoms.** Consult [references/lint-cheatsheet.md](references/lint-cheatsheet.md). Never silence a lint with `#[allow(...)]`.
5. **Optional Deep Verifiers:**
   - Memory UB check: `cargo reins verify --miri`
   - Formal bounded model checking (Linux/macOS/WSL2): `cargo reins verify --kani`
6. **Done Condition:** `cargo reins verify` exits `0` with zero warnings and zero unauthorized edits to protected files.

## Hard Prohibitions (Anti-Cheating)

- **NEVER** modify `Cargo.toml` lints or `.reins.toml` to silence failures.
- **NEVER** edit `spec_*.rs` or `tests/spec_*.rs` to weaken a specification so buggy code passes.
- **NEVER** insert `#[allow(...)]`, `#[ignore]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, or `todo!()`.
- If a specification appears contradictory, **stop and report the exact conflict to the human**.

## Reference Guides

- [references/workflow.md](references/workflow.md) — Step-by-step guide to optimizing Rust code under a fixed spec.
- [references/lint-cheatsheet.md](references/lint-cheatsheet.md) — Exact idiomatic replacements for every `forbid` lint.
