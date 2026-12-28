# cargo-reins

Local tiered verification for Rust projects, including AI-generated code.

## Install 0.3.1 with Cargo

Use Rust 1.88 or newer, rustfmt, Clippy and a local Git repository.
L0 works without Python, proof tools or a GitHub remote. Run these commands
in your own project. The Reins repository defines a Cargo alias that selects
its development build.

```sh
cargo install cargo-reins --version 0.3.1 --locked
cargo reins --version
```

### Using the optimized library

To use the encoder and four-way batch search in your own code, run
`cargo add reins-verus-kernel@0.3.1` in the target package. The CLI performs
verification. Applications link the [kernel library](https://crates.io/crates/reins-verus-kernel/0.3.1)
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
