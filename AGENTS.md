# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** to govern AI-generated Rust code at compile time and verification time.

Before writing or editing Rust code in `crates/`, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, rules, and verification loop.
2. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
3. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` `[workspace.lints]`, `crates/reins-contracts/`, `crates/cargo-reins/`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never silence errors.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[ignore]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `dbg!()` in `crates/`.
3. **Keep code cross-platform.** All code in `crates/` and `xtask/` must compile and pass on Windows, macOS, and Linux across both x86-64 and ARM64 (`aarch64`). Never rely on OS-specific shell scripts or x86-only assumptions unless explicitly gated behind portable fallbacks.
4. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0`.
   (If a human explicitly authorized a spec/lint edit, run `cargo reins verify --allow-spec-edit` and note it clearly in your report.)

## Third-Party Crates

Workspace `[workspace.lints]` only govern crates inside this workspace. Standard crates from `crates.io` can be imported normally without verifying their internals.
