# Release notes

## 0.3.0

### Install and migrate

Install the CLI with `cargo install cargo-reins --version 0.3.0 --locked`.
Run `cargo reins --version` outside this repository, which defines its own
development alias. Install the same CLI in WSL when using the Windows bridge.
Use Rust 1.88+, Clippy, rustfmt and a local Git checkout. L0 needs no external
prover. Use `cargo reins doctor` for the tools required by a project.

- **Changed verification workflow.** Use `cargo reins check` for the old
  development loop. Now `cargo reins verify` runs release tests, configured
  coverage, mutation testing and actual proofs, then checks delivery cases.
  Inspect `cargo reins report` before using a build. Exit codes are 0 for
  success, 1 for failure and 2 for incomplete verification.
- **Existing projects.** Keep existing rules and custom Agent instructions.
  Review new protections for Cargo.lock and optional reins-acceptance.toml.
  Compare the test, Kani and Verus inventories before an owner approves any
  lock update. Commit approved baselines before accepting a delivery.
- **Breaking API change.** The generic `proved_unreachable` function was
  removed. Handle the exceptional branch explicitly. Public trusted operations
  enforce memory and arithmetic preconditions in Release. Invalid calls can
  panic and the performance of existing workloads can change.
- **Scope and evidence.** Select whole packages at initialization. Use
  `inspect --module` for exploratory local review. File hashes and external
  baseline comparison help identify changes. Same-user writes remain possible.
- **Optional tooling.** Python 3.11+ supports WSL, setup previews, benchmarks,
  candidate comparisons and direct machine-code reference checks. An unknown
  code-generation result never establishes absence of runtime checks.

### Packages

Only the CLI, reins-contracts, reins-contracts-macros and reins-proved-ops
are distributed on crates.io. The example, Verus pilot kernel, metrics and
regression packages are local workspace members. Add the contract library via
`cargo add reins-contracts@0.3.0`. Its macros are enabled by default.
Use `reins-proved-ops` only in governed L3 kernels.

[中文升级指南](docs/local.zh-CN.md) · [Agent workflow](skills/rust-rattle-reins/references/local-delivery.md)
