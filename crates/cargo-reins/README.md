# cargo-reins

[简体中文](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/cargo-reins/README.zh-CN.md) · [Documentation](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/README.md)

Check a Rust project locally with a Cargo subcommand. You specify the inputs, expected behavior, package scope and protected files. Reins runs the checks, tests and proofs required for each package, then checks the Release artifacts you will use.

## Install and inspect

Start in your own Git checkout with Rust 1.88 or newer, rustfmt and Clippy. L0 works without Python, proof tools or a remote repository.

```sh
cargo install cargo-reins --locked
cargo reins --version
cargo reins init --dry-run
```

Review the preview before running `cargo reins init`. Generated agent instructions are in English. Use `--lang zh` for Chinese terminal summaries. Skip initialization on a configured project. Review policy, tests and requirements before the first lock. Only with the owner's explicit approval run `cargo reins lock` and commit the baseline.

```sh
cargo reins doctor
cargo reins check
cargo reins verify --fresh
cargo reins report
```

A verify exit code of 0 means the selected scope passed. Code 1 means a check failed. Code 2 means verification is incomplete. Windows uses WSL for Kani. Windows GNU also uses it for coverage and mutation testing. Install matching CLI versions on both sides.

## Give a coding agent a task

Run `cargo reins prompt` to list [six built-in templates](https://github.com/tangent999/rust-rattle-reins/blob/main/README.md#agent-prompts). Try `cargo reins prompt optimize --module src/export`, copy the output into your agent and add your workload and performance target. Omit `--module src/export` to optimize the whole project. Use `performance` for a known hot path, `develop` for a new project and `review` to inspect changes.

The templates work offline before initialization. `cargo reins prompt verify` prints a task in English. To run verification yourself, use `cargo reins verify`.

## Project guides

- [Choose packages or inspect a module](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/acceptance.md). Use `inspect` during development, then verify the complete selected scope.
- [Performance and machine code](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/performance.md). Optional bench, compare, explore, setup and codegen commands use Python 3.11 or newer. Only run trusted programs and projects.
- [Assurance limits](https://github.com/tangent999/rust-rattle-reins/blob/main/THREAT_MODEL.md). Proofs cover the specified properties under their assumptions. Keep the tool, external baseline and receipts under independent control.
