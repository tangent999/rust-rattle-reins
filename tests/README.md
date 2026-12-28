# Run the Reins test suites

[简体中文](README.zh-CN.md) · [Guides](../docs/README.md) · [Recorded results](../docs/benchmarks.md)

Use a Git checkout. The repository's Cargo alias runs the local supervisor. Run these from the root with Rust, Clippy and rustfmt available.

```sh
cargo test --locked -p cargo-reins
cargo reins regression
cargo reins metrics
cargo reins verify --fresh
```

| Suite | Evidence |
|---|---|
| [Regression](regression/) | CLI behavior, bundled agent templates, contracts and library interoperability |
| [Metrics](metrics/) | A clean control, 36 predefined violations and 11-round Release kernel medians |
| Verification | Required build, tests, coverage, mutation testing, Kani and Verus for this workspace |

Only the Reins column of the policy fixture table reports live supervisor results. The Cargo and Clippy annotations are illustrative. Passing all examples does not establish protection against every change.

## Exercise the CLI from another project

Use Python 3.11+ and the absolute path of the binary under test. Replace `CLI` with that path and `NEW_DIR` with a fresh directory. For a local binary, run `cargo build --locked -p cargo-reins` first. On Windows include `.exe`.

```sh
python -B tests/local_acceptance.py CLI
python -B tests/performance.py CLI
python -B tests/component_consumer.py CLI NEW_DIR --registry
```

These cover module selection, bilingual reports, English agent files, benchmark decisions and a separate application using the published kernel. Omit `--registry` to use the local kernel with cached dependencies. On Linux or WSL with cargo-mutants and util-linux, run `python3 -B tests/mutation_limits.py CLI` to exercise allocation failures, low scores and report replay.

See [local verification](../docs/local.md) for tool selection and [Sculta reproduction](../docs/benchmarks.md) for the application benchmarks.
