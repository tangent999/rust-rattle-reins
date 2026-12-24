# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** (`cargo-reins`) to govern AI-generated Rust code with compile-time `forbid` lints, AST anti-cheating audits, protected-file hash locks, and CI enforcement.

Before writing or editing Rust code, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, rules, and verification loop.
2. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
3. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.
4. [THREAT_MODEL.md](THREAT_MODEL.md) — Assurance scope, trusted computing base, and known limitations.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` (root or any member), `clippy.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, `crates/reins-contracts/`, `crates/cargo-reins/`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never run `cargo reins lock` or pass `--allow-spec-edit` on your own.** Updating `reins.lock` is a human-owned action reviewed via `.github/CODEOWNERS`.
3. **Never silence errors or hide tests.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `todo!()`, `unimplemented!()`, `dbg!()`, `std::process::exit()`, `std::process::abort()`, or untyped/error-swallowing `let _ = ...` in governed Rust code. (Note: `clippy.toml` intentionally allows `unwrap`/`expect`/`panic`/indexing inside test functions so tests fail loudly instead of silently skipping assertions.)
4. **Keep code cross-platform.** All code must compile and pass on Windows, macOS, and Linux across both x86-64 and ARM64 (`aarch64`), with MSRV **Rust 1.88+**.
5. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0`.
   Local `cargo reins verify` provides fast feedback; final trust enforcement occurs in protected CI (`cargo reins verify --ci --base origin/main`) and `.github/CODEOWNERS`.

## Third-Party Crates

Workspace `[workspace.lints]` only govern crates inside this workspace. Standard crates from `crates.io` can be imported normally without verifying their internals (treated as trusted axioms — see [THREAT_MODEL.md](THREAT_MODEL.md)).
