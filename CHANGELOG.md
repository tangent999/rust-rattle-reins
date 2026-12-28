# Release notes

[简体中文](CHANGELOG.zh-CN.md)

## 0.5.2 · Prompts for coding agents

- Run `cargo reins prompt` to list six [agent prompts](README.md#agent-prompts). Optimize a project or module, tune a hot path, verify a project, start a new one or review changes.
- Generate English Markdown offline without initialization, Python or a model connection. Use `--lang zh` for Chinese help. Invalid module paths fail without printing a broader task.
- Only the `cargo-reins` CLI changes. Existing projects can keep their policies and baselines.

## 0.5.1

- Generate only English agent guidance in both CLI languages. Existing user files remain untouched during normal initialization.
- Check generated files and template synchronization in regression tests. Human documentation is available in English and Chinese.
- Publish measured [kernel and Sculta comparisons](docs/benchmarks.md) with raw samples. The CLI is the only crate updated in this release.

## 0.5.0 · Performance experiments and proof reuse

See the [experiment guide](docs/performance.md) for paired workloads, held-out verification with `explore`, per-symbol requirements, tool profiles and explicitly pinned proof receipts. Run `verify --fresh` for an independent rerun.

The CLI and kernel move to 0.5.0. The kernel adds `append_decimal_line` and `append_bounded` with exact proof dependencies. Rerun benchmarks for schema 3.

## 0.4.1

- Update the CLI on Windows and in WSL. The libraries stay at 0.4.0. Run `cargo reins doctor` to check where each step runs.
- Bound Linux and WSL mutation test processes with util-linux. Allocation failures receive no detection credit. Existing thresholds and timeout scoring stay in effect.
- Separate interrupted runs (exit 2) from confirmed low scores (exit 1). Preserve completed proof evidence and show pending Release cases separately.

## 0.4.0

- Review named requirements and proposed changes with `spec`. Relate Release observations and real package verification to each requirement. Detect missed counterexamples and track proof inputs on new baselines.
- Preview local source selection and candidate callers. Run filtered and caller tests without changing scope.
- Default CLI summaries to English, opt into Chinese with `--lang zh`. JSON schema 2 uses English status codes. Existing cases remain supported. Reverify after upgrading.
- [Behavior and migration guide](docs/acceptance.md) · [中文说明](docs/acceptance.zh-CN.md).

## 0.3.1

- The optional `reins-verus-kernel` library is available on crates.io for the first time.
  Run `cargo add reins-verus-kernel@0.3.1` to use it. The demo, regression and metrics
  packages remain workspace-only.
- Interleave four independent lower bounds on one thread, preserving order
  and first-match semantics. Short tails use the scalar algorithm.
- Cache three-byte prefixes to reject hash collisions early. Bound the
  two match windows before the word comparison loop. Public memory guards
  and all previous proof obligations remain enabled.
- Add golden wire vectors, duplicate and remainder cases, and a test that
  checks the packaged test oracle against the workspace reference.
- See [benchmark results](docs/performance-0.3.1.md) and [installation](docs/local.zh-CN.md).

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
