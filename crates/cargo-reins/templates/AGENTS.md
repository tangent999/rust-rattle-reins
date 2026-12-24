# Working with this repository (AI Agent Contract)

This repository uses **rust-rattle-reins** (`cargo-reins`) to govern AI-generated Rust code at compile time and verification time.

Before writing or editing Rust code, read:
1. [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) — Core workflow, rules, and verification loop.
2. [skills/rust-rattle-reins/references/lint-cheatsheet.md](skills/rust-rattle-reins/references/lint-cheatsheet.md) — Idiomatic fixes for every `forbid` lint.
3. [skills/rust-rattle-reins/references/workflow.md](skills/rust-rattle-reins/references/workflow.md) — How to optimize performance under a fixed specification.

## Non-Negotiable Rules

1. **Never weaken the reins.** Do NOT edit `Cargo.toml` `[lints]` / `[workspace.lints]`, `.reins.toml`, or any protected spec file (`**/spec_*.rs`) unless the human user explicitly asks you to.
2. **Never silence errors.** Do NOT add `#[allow(...)]`, `#![allow(...)]`, `#[ignore]`, `unsafe`, `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `dbg!()` in governed Rust code.
3. **Keep code cross-platform.** Code must compile and pass on Windows, macOS, and Linux across x86-64 and ARM64 (`aarch64`).
4. **Always run the supervisor gate before finishing:**
   ```sh
   cargo reins verify
   ```
   A task is NOT complete until `cargo reins verify` exits with code `0`.
   (If a human explicitly authorized a spec/lint edit, run `cargo reins verify --allow-spec-edit` and note it clearly.)

## Third-Party Crates

`[lints]` / `[workspace.lints]` only govern your own crate(s). Standard crates from `crates.io` can be imported normally without verifying their internals.
