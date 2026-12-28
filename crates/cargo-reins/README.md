# `cargo-reins`

> **Local acceptance (current branch)** — See [the delivery workflow](../../skills/rust-rattle-reins/references/local-delivery.md) and [Chinese guide](../../docs/local.zh-CN.md).
> Use **cargo reins check** during development and **cargo reins verify** for actual tiered verification, Release tests and delivery.
> Earlier v0.2.2 measurements and zero-check descriptions below are historical. Public memory preconditions now remain active in Release.
> Independent baseline comparison does not isolate same-user permissions.

**Cross-platform AI governance & tiered assurance supervisor for Rust (`cargo reins init` / `lock` / `verify` / `audit` / `coverage` / `mutants` / `kani` / `verus`).**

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

# 1. Inject `forbid` lints, `clippy.toml`, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and complete AI Skills
#    (including `skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md`)
cargo reins init

# 2. Generate `reins.lock` (SHA-256 hashes of protected files + test & Kani harness inventories)
cargo reins lock

# 3. Commit the baseline & protect `reins.lock` / specs via CI + `.github/CODEOWNERS`
git add -A && git commit -m "chore: initialize rust-rattle-reins governance"

# 4. Run the L0/L2 supervision pipeline locally (fast feedback; enforce `--ci --base` in CI)
cargo reins verify

# 5. Run L1 coverage / mutation gates, L2 Kani proofs, and L3 Verus deductive proofs
cargo reins coverage
cargo reins mutants
cargo reins kani          # Linux / macOS / Windows WSL2
cargo reins verus         # Windows / macOS / Linux (L3 Verus crates)
```

## Features

- **Cross-platform pure Rust**: runs natively on Windows, macOS, and Linux (`x86-64` and `ARM64`), MSRV **Rust 1.88+**.
- **Per-crate Tiered Assurance Levels (`L0` / `L1` / `L2` / `L3`)** in `.reins.toml` (`[levels]`, `[l1]`, `[l2]`, `[l3]`).
- **Auto-discovers single-crate and workspace projects via `cargo metadata`**: verifies every `L0`–`L2` member inherits `[lints] workspace = true` and every `L3` member enforces `[package.metadata.verus] verify = true` with strictly allow-listed Verus-proved lint policy.
- **Zero burden on third-party crates**: workspace/package lints only govern *your* crates, never `crates.io` dependencies.
- **Comprehensive L0 / L1 / L2 / L3 / L3+ supervision pipeline**:
  1. `syn` AST anti-cheating source audit (blocks `#[allow]`, `#[expect]`, `#[ignore]`, nested `cfg_attr`, always-false `#[cfg(any())]`/`#[cfg(false)]`, off-matrix/unpaired platform `cfg` in tests, `todo!`/`unimplemented!`/`dbg!`, out-of-tree `#[path = ".."]` & `include!("../...")`, L2 `#[cfg(kani)]` divergence / `kani::assume` / `#[kani::should_panic]`, L3 `#[cfg(verus_only)]` divergence / `assume` / `admit` / `admit::<()>()` / `axiom fn` / `#[verifier::external*]` / `#[verus::trusted]` / `use ...::verus as ...`, and `P3-G` unauthorized `reins-proved-ops` usage outside L3 `verus!` blocks)
  2. Manifest lint-inheritance, L3 Verus metadata, `P3-G` `reins-proved-ops` dependency scoping & ancestor `.cargo/config` rustflags guard (blocks detached member manifests and `--cap-lints`; neutralizes `RUSTFLAGS` with `CARGO_ENCODED_RUSTFLAGS=""`)
  3. Protected-file SHA-256 lock (`reins.lock` v3, incl. `crates/reins-proved-ops/`) & fail-closed Git tamper guard (`git status` + `--base <ref>` diff for CI)
  4. Static **L2** per-`pub fn` contract & `#[kani::proof_for_contract]` coverage audit + Static **L3** `verus!`, `ensures`/`returns`, `P3-G` private-fn closure, and public API-safety coverage audit (runs on all platforms with zero external tools)
  5. Formatting (`cargo fmt --all -- --check`) + strict compile-time `forbid` gate (`cargo clippy --all-targets -- -D warnings`)
  6. Tests with `-- --include-ignored` + doc-tests + test, Kani harness & Verus L3 item inventory checks against `reins.lock`
  7. **L1** `cargo reins coverage` (`cargo-llvm-cov`) & `cargo reins mutants` (`cargo-mutants`)
  8. **L2** `cargo reins kani` (`cargo kani -Z function-contracts`) & **L3/L3+** `cargo reins verus` (`cargo verus verify -- --no-cheating`) & optional `--miri`

> **Trust Anchor**: Local `cargo reins check` provides fast feedback, while **protected CI (`cargo reins check --ci --base origin/main`) + `.github/CODEOWNERS`** enforces tampering resistance. See [`THREAT_MODEL.md`](https://github.com/tangent999/rust-rattle-reins/blob/main/THREAT_MODEL.md).

## License

Apache-2.0. See [NOTICE](https://github.com/tangent999/rust-rattle-reins/blob/main/NOTICE) for attribution to `anthropics/rattle`.
