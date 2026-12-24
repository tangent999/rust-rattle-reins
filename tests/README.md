# `tests/` — Verification, Regression & Quantitative Metrics

This directory separates two distinct kinds of test suites:

| Folder | Purpose | Command |
|---|---|---|
| [`tests/metrics/`](metrics/) | **Zero-token, reproducible quantitative benchmarks**: (1) Live 18-attack Red-Team AI Bypass Regression Suite (incl. E1–E6), (2) Release Throughput (MB/s) & Zero-Overhead Contract Proof. | `cargo reins metrics` |
| [`tests/regression/`](regression/) | **Release regression suite** (发版回归用例) verifying end-to-end crate behavior, CLI governance gates, and backward-compatible wire formats before cutting a release. | `cargo reins regression` |
