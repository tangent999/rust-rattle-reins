# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** (`cargo-reins`) to govern AI-generated Rust code with compile-time `forbid` lints, AST anti-cheating audits, protected-file hash locks, and CI enforcement.

Before writing or editing Rust code, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, rules, and verification loop.
2. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
3. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` (root or any member), `clippy.toml`, `.reins.toml`, `reins.lock`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never run `cargo reins lock` or pass `--allow-spec-edit` on your own.** Updating `reins.lock` is a human-owned action reviewed via `CODEOWNERS`.
3. **Never silence errors or hide tests.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, `#[ignore]`, `#[cfg_attr(..., ignore/allow)]`, `#[cfg(any())]`, `#[cfg(false)]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `unreachable!()`, `todo!()`, `unimplemented!()`, `dbg!()`, `std::process::exit()`, `std::process::abort()`, or untyped/error-swallowing `let _ = ...` in governed Rust code.
4. **Keep code cross-platform.** Code must compile and pass on Windows, macOS, and Linux across x86-64 and ARM64 (`aarch64`).
5. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0`.

## Third-Party Crates

`[lints]` / `[workspace.lints]` only govern your own crate(s). Standard crates from `crates.io` can be imported normally without verifying their internals (treat them as trusted axioms and audit additions via `CODEOWNERS`).
