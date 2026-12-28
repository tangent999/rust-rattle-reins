# 0.3.1 performance and compatibility

[简体中文](performance-0.3.1.zh-CN.md)

These historical results compare v0.3.1 with v0.3.0 on one Intel Core Ultra 7 270K Plus, single-threaded default Release on WSL x86-64 Rust 1.101.0 and Windows x86-64 MSVC 1.100.1. Each cell is the median of five paired throughput changes, each run taking the median of 11 rounds.

| Workload | WSL | Windows |
|---|---:|---:|
| RLE encode | +22.6% | +18.3% |
| JSON encode | +20.9% | +11.1% |
| High entropy encode | +806.4% | +443.2% |
| Lower bounds 4K | +57.8% | +72.9% |
| Lower bounds 64K | +45.7% | +76.3% |

The encoder uses a 1 KiB prefix cache and bounded windows on 2 MiB inputs. Four interleaved searches reuse sorted vectors, excluding construction from 250,000 queries. One Windows pair lost 3.7% on RLE and 8.1% on JSON. The worst unchanged control median was −4.2% on WSL CSR 4K. Public Release guards remain active. The 10,000 seeded compatibility cases had identical bytes. This is a sample comparison, separate from the decoding and lower-bound proofs.

Build each checkout with `cargo build --release --locked --bin throughput_bench`. Alternate the order of the two executables on each pair. Save UTF-8 output as base-1.log and optimized-1.log through pair five. Run `python3 tests/compare_throughput.py LOG_DIRECTORY --pairs 5 --max-drop-pct 5`. Measure your application and creation costs separately.
