# `tests/` — Verification, Regression & Quantitative Metrics

This directory separates two distinct kinds of test suites:

| Folder | Purpose | Command |
|---|---|---|
| [`tests/metrics/`](metrics/) | **Zero-token, reproducible quantitative benchmarks**: (1) Live 27-attack Red-Team AI Bypass Regression Suite (E1–E6, P2-A..D & P3-A..C), (2) Release Throughput (MB/s: Plain Oracle vs L2 Fast vs L3 Verus Kernel) & Zero-Overhead Contract Proof. | `cargo reins metrics` |
| [`tests/regression/`](regression/) | **Release regression suite** (发版回归用例) verifying end-to-end crate behavior, CLI governance gates, and backward-compatible wire formats before cutting a release. | `cargo reins regression` |
