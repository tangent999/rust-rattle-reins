# `tests/` — Verification, Regression & Quantitative Metrics

This directory separates two distinct kinds of test suites:

| Folder | Purpose | Command |
|---|---|---|
| [`tests/metrics/`](metrics/) | **Zero-token, reproducible quantitative benchmarks**: (1) Live 33-attack Red-Team AI Bypass Regression Suite (E1–E6, E2-B, P2-A..E & P3-A..F), (2) Release Throughput (MB/s: Plain Oracle vs L2 Fast vs L3 Verus Kernel, encode & decode) & Zero-Overhead Contract Proof. | `cargo reins metrics` |
| [`tests/regression/`](regression/) | **Release regression suite** verifying end-to-end crate behavior, CLI governance gates, and backward-compatible wire formats before cutting a release. | `cargo reins regression` |

Run `python tests/local_acceptance.py PATH_TO_CARGO_REINS` for isolated CLI, module and report checks. [中文](README.zh-CN.md)

On Linux or WSL with cargo-mutants and util-linux, run `python3 tests/mutation_limits.py target/debug/cargo-reins` after building the CLI. It checks real allocation failures, low scores and bilingual report replay.

Run `python -B tests/performance.py CLI_PATH` for experiments and receipt binding. Run `python tests/component_consumer.py CLI_PATH NEW_DIRECTORY` to benchmark a separate app. Add `--registry` to exercise the published kernel.
