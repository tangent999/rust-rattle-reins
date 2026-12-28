# cargo-reins

## 0.5.0 · Performance experiments and proof reuse

See the [experiment guide](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/performance.md) for paired workloads, held-out verification with `explore`, per-symbol requirements, tool profiles and explicitly pinned proof receipts. Run `verify --fresh` for an independent rerun.

Local tiered verification for Rust projects, including AI-generated code.

## Install 0.5.0 with Cargo

Use Rust 1.88 or newer, rustfmt, Clippy and a local Git repository.
L0 works without Python, proof tools or a GitHub remote. Run these commands
in your own project. The Reins repository defines a Cargo alias that selects
its development build.

```sh
cargo install cargo-reins --version 0.5.0 --locked
cargo reins --version
```

## Where verification runs

Run `cargo reins doctor` to see the platform and tools for each planned check.
On Windows, `verify` uses WSL for Kani. The Windows GNU build also uses WSL
for coverage and mutation testing. The MSVC build uses WSL for those two
steps when `REINS_WSL` is set. Install the same CLI version in both environments
and rerun `verify` after upgrading.

Linux and WSL need `/usr/bin/prlimit` from util-linux. Reins chooses 1–3
workers and limits virtual address space to 512–2048 MiB per Cargo test
executable, including the unmutated baseline. Compilers, the whole VM and
native Windows tests have no such cap. Use the native Linux target without
a custom runner. Rust allocation failures earn no detection credit. Timeouts
retain their existing score.

An interrupted run or an allocation failure that leaves the verdict uncertain
returns `incomplete` (exit 2). A confirmed score below policy returns `failed`
(exit 1). Neither authorizes delivery. Use `cargo reins report` for the last
result and open the listed `mutants.log` for details. Earlier proofs remain
visible. Release cases waiting for verification are marked pending in JSON.

### Review one requirement or one module

Run `cargo reins spec` to see example expectations, missing evidence and contract hints.
Compare a complete proposal with `cargo reins spec --proposal candidate.toml`.
Start small with `cargo reins init --module src/export --dry-run`, then use
`cargo reins inspect --module src/export --test-filter exports --caller ui`.
A preview or local test cannot certify the entire package.

[Examples and migration](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/acceptance.md) · [中文](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/acceptance.zh-CN.md).
English is the default. Add `--lang zh` for Chinese summaries. JSON schema 2 uses
`passed`, `failed`, `incomplete` and `diagnostic`. Reverify after upgrading.

### Using the optimized library

To use the encoder and four-way batch search in your own code, run
`cargo add reins-verus-kernel@0.5.0` in the target package. The CLI performs
verification. Applications link the [kernel library](https://crates.io/crates/reins-verus-kernel/0.5.0)
separately. Cargo consumers do not need a local proof toolchain to run the code.

### First use

Save any existing work. Preview changes before applying them at the Cargo
root. To select packages, add `-p exporter -p geometry` to both init
commands, substituting your actual package names.

```sh
cargo reins init --dry-run
cargo reins init
cargo reins doctor
```

Have the owner review the scope, assurance levels and examples before running
`cargo reins lock`. Inspect the diff and commit the approved files and lock to
the local Git repository. Upgrading from 0.2.x? Review the [migration notes](https://github.com/tangent999/rust-rattle-reins/blob/main/CHANGELOG.md)
before updating an existing baseline.

### Each delivery

```sh
cargo reins check
cargo reins verify
cargo reins report
```

Use `check` during development. Final `verify` adds release tests, the required
coverage, mutation and proof tools for the selected packages, and configured
delivery examples. `report` rechecks the latest result and file hashes.
Check the package scope first. Verification and reporting return 0 for success,
1 for failure and 2 for incomplete evidence.

[Agent workflow](https://github.com/tangent999/rust-rattle-reins/blob/main/skills/rust-rattle-reins/references/local-delivery.md) · [中文指南](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/local.zh-CN.md) · [Release notes](https://github.com/tangent999/rust-rattle-reins/blob/main/CHANGELOG.md)

## Tools by level

- **L0** checks the approved baseline, Rust sources, formatting, Clippy, tests and release build.
- **L1** adds coverage and mutation tests.
- **L2** adds bounded verification of Kani contracts.
- **L3** uses Verus with `--no-cheating`. Verus macros do not participate in ordinary mutation testing.

Run `cargo reins doctor` to inspect a project. The optional `setup`, `bench`,
`compare` and `codegen` commands and the WSL bridge need Python 3.11+.
For Windows projects that use WSL, install the same CLI version in WSL too.
The CLI embeds the helper scripts and Agent templates. A separate source
checkout is unnecessary.

For independent review run a trusted `cargo-reins verify --baseline PATH`
with a reviewed lock outside the project. A shared writable user account
still permits changes to tools and records.

## License

Apache-2.0. See [NOTICE](https://github.com/tangent999/rust-rattle-reins/blob/main/NOTICE) for attribution to `anthropics/rattle`.
