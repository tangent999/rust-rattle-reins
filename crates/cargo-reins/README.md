# `cargo-reins`

**Cross-platform compile-time AI governance supervisor for Rust (`cargo reins init` / `verify` / `audit`).**

Part of [`rust-rattle-reins`](https://github.com/tangent999/rust-rattle-reins), inspired by Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0).

## Install

```sh
# From crates.io (once published)
cargo install cargo-reins

# Or directly from GitHub right now
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins
```

## Quick Start in Any Existing Rust Project

```sh
cd your-rust-project

# 1. Inject un-bypassable `forbid` lints, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and AI Skills
cargo reins init

# 2. Commit the baseline so protected specs & Cargo.toml lints are tamper-locked
git add -A && git commit -m "chore: initialize rust-rattle-reins governance"

# 3. Require your AI coding agent to pass this single cross-platform gate on every change
cargo reins verify
```

## Features

- **Zero external dependencies, pure Rust**: works natively on Windows, macOS, and Linux (`x86-64` and `ARM64`).
- **Auto-detects single-crate and workspace projects**: configures `[lints]` or `[workspace.lints]` safely without clobbering existing files (supports `--dry-run` and `--force`).
- **Zero burden on third-party crates**: workspace/package lints only govern *your* code, never `crates.io` dependencies.
- **5-gate AI supervision pipeline**:
  1. Anti-cheating source audit (blocks `#[allow]`, `#[ignore]`, `todo!`, `unimplemented!`, `dbg!`)
  2. Git protected-file tamper guard (blocks unauthorized edits to `Cargo.toml`, `.reins.toml`, `**/spec_*.rs`)
  3. Formatting check (`cargo fmt --all -- --check`)
  4. Strict compile-time `forbid` gate (`cargo clippy --all-targets -- -D warnings`)
  5. Unit & oracle differential tests (`cargo test`), plus optional `--miri` and `--kani`

## License

Apache-2.0. See [NOTICE](https://github.com/tangent999/rust-rattle-reins/blob/main/NOTICE) for attribution to `anthropics/rattle`.
