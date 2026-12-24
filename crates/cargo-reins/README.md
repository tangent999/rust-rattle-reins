# `cargo-reins`

**Cross-platform AI governance supervisor for Rust (`cargo reins init` / `lock` / `verify` / `audit`).**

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

# 1. Inject `forbid` lints, `clippy.toml`, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and AI Skills
cargo reins init

# 2. Generate `reins.lock` (SHA-256 hashes of protected files + baseline test inventory)
cargo reins lock

# 3. Commit the baseline & protect `reins.lock` / specs via CI + `.github/CODEOWNERS`
git add -A && git commit -m "chore: initialize rust-rattle-reins governance"

# 4. Run the 6-gate verification pipeline (fast local feedback; enforce `--ci --base` in CI)
cargo reins verify
```

## Features

- **Cross-platform pure Rust**: runs natively on Windows, macOS, and Linux (`x86-64` and `ARM64`), MSRV **Rust 1.88+**.
- **Auto-discovers single-crate and workspace projects via `cargo metadata`**: verifies every workspace member inherits `[lints] workspace = true` with zero local overrides.
- **Zero burden on third-party crates**: workspace/package lints only govern *your* crates, never `crates.io` dependencies.
- **6-gate AI supervision pipeline (L0 Hardened Guardrail)**:
  1. `syn` AST anti-cheating source audit (blocks `#[allow]`, `#[expect]`, `#[ignore]`, `cfg_attr(..., ignore/allow)`, always-false `#[cfg(any())]` / `#[cfg(false)]`, `todo!`, `unimplemented!`, `dbg!`, including inside `macro_rules!`)
  2. Manifest lint-inheritance & ancestor `.cargo/config` rustflags guard (blocks detached member manifests and `--cap-lints` overrides; neutralizes `RUSTFLAGS` with `CARGO_ENCODED_RUSTFLAGS=""`)
  3. Protected-file SHA-256 lock (`reins.lock`) & fail-closed Git tamper guard (`git status` + `--base <ref>` diff for CI)
  4. Formatting check (`cargo fmt --all -- --check`)
  5. Strict compile-time `forbid` gate (`cargo clippy --all-targets -- -D warnings`, with `clippy.toml` blocking `std::process::abort` while letting tests fail loudly)
  6. Unit/integration tests run with `-- --include-ignored` + doc-tests + test inventory check against `reins.lock` (plus optional `--miri` and `--kani`)

> **Trust Anchor**: Local `cargo reins verify` provides fast feedback, while **protected CI (`cargo reins verify --ci --base origin/main`) + `.github/CODEOWNERS`** enforces tampering resistance. See [`THREAT_MODEL.md`](https://github.com/tangent999/rust-rattle-reins/blob/main/THREAT_MODEL.md).

## License

Apache-2.0. See [NOTICE](https://github.com/tangent999/rust-rattle-reins/blob/main/NOTICE) for attribution to `anthropics/rattle`.
