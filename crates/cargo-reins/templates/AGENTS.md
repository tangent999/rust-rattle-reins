# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** (`cargo-reins`) to govern AI-generated Rust code across **Tiered Assurance Levels (L0–L3+)**: compile-time `forbid` lints, AST anti-cheating audits, protected-file & Kani/Verus inventory hash locks (`reins.lock` v3), source coverage (`cargo-llvm-cov`), mutation testing (`cargo-mutants`), Kani native function contracts (`#[reins::requires]`/`#[reins::ensures]`), Verus unbounded deductive proofs (`verus!` / `--no-cheating`), L3+ proved zero-check execution (`reins-proved-ops`), and CI enforcement.

Read skills/rust-rattle-reins/references/local-delivery.md for scope, evidence and measurement.
Use cargo reins check while editing. Finish with cargo reins verify. GitHub CI is optional.

Before writing or editing Rust code, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, L0–L3+ rules, and verification loop.
2. [skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md](skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md) — How to use `cargo-reins` / `reins-contracts` / `reins-proved-ops`, configure L0–L3 audits in `.reins.toml` & `Cargo.toml`, and apply L3+ zero-check speedups.
3. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
4. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` (root or any member), `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, `crates/reins-proved-ops/`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never run `cargo reins lock` or pass `--allow-spec-edit` on your own.** Updating `reins.lock` is a human-owned action reviewed via `CODEOWNERS`.
3. **Never silence errors, hide tests, or fake formal proofs.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `#[path = "../..."]`, `include!("../...")`, `#[cfg(kani)]` divergence in `src/` function bodies, `kani::assume(...)` in `src/` bodies, `kani::assume(false)`, `#[kani::should_panic]`, `#[cfg(verus_only)]` on non-`use` items, `#[cfg(verus_keep_ghost*)]`, `use ...::verus as ...`, Verus `assume(...)`/`admit()`/`axiom fn`/`assume_specification`/`#[verifier::external*]`/`#[verus::trusted]` in governed non-spec `src/`, `reins-proved-ops` usage in non-L3 crates or outside `verus! { ... }` (`P3-G`), `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `todo!()`, `unimplemented!()`, `dbg!()`, `std::process::exit()`, `std::process::abort()`, or untyped/error-swallowing `let _ = ...` in governed Rust code.
4. **Satisfy L2 / L3 formal coverage and `P3-G` zero-check rules.** Every non-`spec_*` `pub fn` in an L2 crate must carry `#[reins::requires]`/`#[reins::ensures]`/`#[reins::modifies]` and a matching `#[kani::proof_for_contract(...)]` harness. Every non-`spec_*` `pub fn` in an L3 crate must live inside `verus! { ... }` with an `ensures`/`returns` specification and pass `cargo reins verus` (`--no-cheating`) with no unchecked public `requires` (use `#[verifier::type_invariant]` for invariant-carrying structs). For L3+ zero-check speed, keep `unsafe_code = "forbid"` in the kernel crate, lower Z3-proved bounds/capacity invariants exclusively via `reins-proved-ops` inside `verus! { ... }`, and place every executable `fn` (public and private) inside `verus! { ... }`. Never delete locked Kani harnesses or Verus items.
5. **Keep code cross-platform.** Code must compile and pass on Windows, macOS, and Linux across x86-64 and ARM64 (`aarch64`).
6. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0`.

## Third-Party Crates

`[lints]` / `[workspace.lints]` only govern your own crate(s). Standard crates from `crates.io` can be imported normally without verifying their internals (treat them as trusted axioms and audit additions via `CODEOWNERS`).
