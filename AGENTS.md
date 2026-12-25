# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** (`cargo-reins`) to govern AI-generated Rust code across **Tiered Assurance Levels (L0–L2)**: compile-time `forbid` lints, AST anti-cheating audits, protected-file & Kani-harness hash locks (`reins.lock`), source coverage (`cargo-llvm-cov`), mutation testing (`cargo-mutants`), Kani native function contracts (`#[reins::requires]`/`#[reins::ensures]`), and CI enforcement.

Before writing or editing Rust code, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, L0/L1/L2 rules, and verification loop.
2. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
3. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.
4. [THREAT_MODEL.md](THREAT_MODEL.md) — Assurance scope (L0–L2), trusted computing base, and known limitations.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` (root or any member), `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, `crates/reins-contracts/`, `crates/reins-contracts-macros/`, `crates/cargo-reins/`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never run `cargo reins lock` or pass `--allow-spec-edit` on your own.** Updating `reins.lock` is a human-owned action reviewed via `.github/CODEOWNERS`.
3. **Never silence errors, hide tests, or fake formal proofs.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `#[path = "../..."]`, `#[cfg(kani)]` divergence in `src/` function bodies, `kani::assume(...)` in `src/` bodies, `kani::assume(false)`, `#[kani::should_panic]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `todo!()`, `unimplemented!()`, `dbg!()`, `std::process::exit()`, `std::process::abort()`, or untyped/error-swallowing `let _ = ...` in governed Rust code. (Note: `clippy.toml` intentionally allows `unwrap`/`expect`/`panic`/indexing inside `#[test]` functions so tests fail loudly.)
4. **Satisfy L2 contract coverage on L2 crates.** Every non-`spec_*` `pub fn` in an L2 crate must carry `#[reins::requires]`/`#[reins::ensures]`/`#[reins::modifies]` and a matching `#[kani::proof_for_contract(...)]` harness. Never delete locked Kani harnesses.
5. **Keep code cross-platform.** All code must compile and pass on Windows, macOS, and Linux across both x86-64 and ARM64 (`aarch64`), with MSRV **Rust 1.88+**.
6. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0` (and for L1/L2 changes, verify with `cargo reins coverage`, `cargo reins mutants`, and `cargo reins kani` where available / in CI).

## Third-Party Crates

Workspace `[workspace.lints]` only govern crates inside this workspace. Standard crates from `crates.io` can be imported normally without verifying their internals (treated as trusted axioms — see [THREAT_MODEL.md](THREAT_MODEL.md)).
