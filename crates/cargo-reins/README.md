# `cargo-reins`

**Cross-platform AI governance & tiered assurance supervisor for Rust (`cargo reins init` / `lock` / `verify` / `audit` / `coverage` / `mutants` / `kani`).**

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

# 2. Generate `reins.lock` (SHA-256 hashes of protected files + test & Kani harness inventories)
cargo reins lock

# 3. Commit the baseline & protect `reins.lock` / specs via CI + `.github/CODEOWNERS`
git add -A && git commit -m "chore: initialize rust-rattle-reins governance"

# 4. Run the L0/L2 supervision pipeline locally (fast feedback; enforce `--ci --base` in CI)
cargo reins verify

# 5. Run L1 coverage / mutation gates and L2 Kani formal proofs
cargo reins coverage
cargo reins mutants
cargo reins kani          # Linux / macOS / Windows WSL2
```

## Features

- **Cross-platform pure Rust**: runs natively on Windows, macOS, and Linux (`x86-64` and `ARM64`), MSRV **Rust 1.88+**.
- **Per-crate Tiered Assurance Levels (`L0` / `L1` / `L2` / `L3`)** in `.reins.toml` (`[levels]`, `[l1]`, `[l2]`).
- **Auto-discovers single-crate and workspace projects via `cargo metadata`**: verifies every workspace member inherits `[lints] workspace = true` with zero local overrides.
- **Zero burden on third-party crates**: workspace/package lints only govern *your* crates, never `crates.io` dependencies.
- **Comprehensive L0 / L1 / L2 supervision pipeline**:
  1. `syn` AST anti-cheating source audit (blocks `#[allow]`, `#[expect]`, `#[ignore]`, nested `cfg_attr`, always-false `#[cfg(any())]`/`#[cfg(false)]`, `todo!`/`unimplemented!`/`dbg!`, out-of-tree `#[path = ".."]`, plus L2 `#[cfg(kani)]` code divergence, `kani::assume` in `src/`, `kani::assume(false)`, and `#[kani::should_panic]`)
  2. Manifest lint-inheritance & ancestor `.cargo/config` rustflags guard (blocks detached member manifests and `--cap-lints`; neutralizes `RUSTFLAGS` with `CARGO_ENCODED_RUSTFLAGS=""`)
  3. Protected-file SHA-256 lock (`reins.lock` v2) & fail-closed Git tamper guard (`git status` + `--base <ref>` diff for CI)
  4. Static **L2** per-`pub fn` contract & `#[kani::proof_for_contract]` coverage audit + locked `[kani]` harness inventory (runs on all platforms with zero external tools)
  5. Formatting (`cargo fmt --all -- --check`) + strict compile-time `forbid` gate (`cargo clippy --all-targets -- -D warnings`)
  6. Tests with `-- --include-ignored` + doc-tests + test inventory check against `reins.lock`
  7. **L1** `cargo reins coverage` (`cargo-llvm-cov` line & region thresholds) & `cargo reins mutants` (`cargo-mutants` kill-score threshold)
  8. **L2** `cargo reins kani` (`cargo kani -Z function-contracts`) & optional `--miri`

> **Trust Anchor**: Local `cargo reins verify` provides fast feedback, while **protected CI (`cargo reins verify --ci --base origin/main`) + `.github/CODEOWNERS`** enforces tampering resistance. See [`THREAT_MODEL.md`](https://github.com/tangent999/rust-rattle-reins/blob/main/THREAT_MODEL.md).

## License

Apache-2.0. See [NOTICE](https://github.com/tangent999/rust-rattle-reins/blob/main/NOTICE) for attribution to `anthropics/rattle`.
