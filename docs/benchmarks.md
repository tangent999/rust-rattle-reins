# Evidence from Sculta and the Reins test suites

[简体中文](benchmarks.zh-CN.md) · [Guides](README.md) · [Data](data/)

**Decision.** For repeated large OBJ exports with enough RAM, test the buffered implementation. For a memory-constrained worker, start with upstream fat LTO. On small inputs the difference can be less than a process launch. Measure synchronization separately when the file must be durable.

## How to check the README numbers

The [README](../README.md#sculta-3d-modeling-and-obj-export) reports a second run of the CLI, assembly and box benchmarks. We matched all six CLI binaries per platform to the recorded SHA-256 digests before timing. The tables below retain the first run. For example, the coefficient of variation for the ten-part export with `sculta-reins` on WSL2 was [93.92% in the first run](data/wsl/ultra_complex.json) and 1.87% in the repeat. The paired code comparison and the 10.15 GiB experiment are separate measurements shared by both pages.

Download the [Windows trials](data/windows/sculta-repeat.csv) or [WSL2 trials](data/wsl/sculta-repeat.csv). Times are in milliseconds. Use the same platform for both sides of each comparison.

- For `whole_assembly`, each row already totals one round. Take the median per build. The coefficient of variation is the sample standard deviation divided by the mean.
- For `core22` and `horology`, take each case's median and sum those medians. For `stress`, report each case separately. Divide control time by candidate time before rounding.
- For `box`, compare `box_reference_ms` and `sculta_reins_ms` within each case. Blank columns indicate an inapplicable measurement.
- The [mesh inventory](data/sculta-meshes.csv) gives full hashes for the 10 large models, 12 watch parts and 7 horology meshes. Each face with *n* vertices counts as *n* − 2 equivalent triangles. The CLI trial files show only hash prefixes.

## What was compared

One Intel Core Ultra 7 270K Plus, Windows 11 x86-64 GNU Rust 1.100.1 and WSL2 Linux x86-64 GNU Rust 1.101.0. The Sculta harness requests CPU 2. Treat these as local observations. The host was shared during parts of the run. Compare variants within the same row.

- [Sculta upstream ed00cbd](https://github.com/ShuaixinHuang/sculta-rattle/tree/ed00cbd2ae5e921eb0c152c94020c62ef10b4f7d) supplied the original Rust body, horology profile and cases. Remove the dialect header and follow the upstream composition boundaries. Build both programs with `rustc --edition=2021 -D warnings -O` and also with `-C opt-level=3 -C lto=fat -C codegen-units=1` in place of `-O`.
- [Sculta Reins e97b68d](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3) uses `cargo build --locked --release --bins` with the latter optimization settings. The implementation, dependencies and build system differ. The gap to upstream cannot be attributed to proof or any single optimization.
- [Reins 0.5.0](https://github.com/tangent999/rust-rattle-reins/tree/v0.5.0) ran fresh Sculta verification against an external lock. The two [Windows executable hashes](data/windows/binaries.json) match the [verification record](data/windows/sculta-verification.json). The [Linux executables](data/wsl/binaries.json) are separate measurement builds. No claim of cross-platform byte identity or isolation from a user with write access.

## Correctness before speed

Both environments matched the reference for 22 official cases, 44 compatibility checks including exit status and diagnostics, and seven horology cases. The compatibility script's fixed caption says 36. Its executed counter reports 44/44. The three builds agreed on the timed output files within each OS. The file export tests also compared SHA-256 digests.

| Package | Lines / regions | Mutation score | Formal result |
|---|---:|---:|---|
| sculta-reins · L1 | 91.5% / 84.1% | 94.1% | Three application acceptance cases |
| sculta-parse · L2 | 96.8% / 96.8% | 82.8% | 13 Kani harnesses |
| sculta-kernel · L3 | 96.4% / 96.1% | Outside mutation scope | 157 Verus checks |

The application tests cover face order and coordinates, rejecting excessive mesh sizes without partial output, and rejecting fractional flute counts. Application mutations included 839 caught, 52 missed, one timeout, one allocation failure and one unviable change. The parser had 206 caught, 43 missed, one timeout and one unviable change. Both cleared the 80% threshold. These scores leave test gaps.

Two optional code inspections (`append_rail_faces` and `append_closed_grid_faces`) returned unknown due to unresolved transfers. Neither establishes absence of bounds checks.

## The effect of two edits

The [paired experiment](data/windows/paired.json) compares [525f4a1](https://github.com/tangent999/sculta-reins/tree/525f4a1aba7889f5e8f33bd95b426ae607575fd1) with e97b68d. The new code writes four decimal digits per step using two proved pairs and estimates 96 bytes per vertex when preallocating large output buffers. The proof covers the digit representation. Capacity planning is a performance heuristic.

On Windows, we checked all 258,531,715 bytes first, then alternated the order for 13 pairs with stdout redirected to NUL. Each sample sums the process times for one suite. These are medians of those totals.

| Suite | Before | After | Time change | Faster pairs |
|---|---:|---:|---:|---:|
| 10 large models | 369.731 ms | 340.761 ms | −7.84% | 13/13 |
| 12 watch parts | 90.761 ms | 89.430 ms | −1.47% | 11/13 |

A [fresh-target repeat](data/windows/paired-repeat.json) used the same source and a rebuilt candidate with different executable hashes. Large models improved again, 368.732 → 346.853 ms (−5.93%, 13/13). Watch parts regressed, 86.250 → 89.493 ms (+3.76%, 3/13 wins). There is no consistent watch speedup. Neither experiment estimates persistent storage throughput.

## Process time with file output

The CLI suite rotates launch order and checks output hashes. Sum each case's median across 15 rounds for the 22 official cases and nine rounds for each other suite. Windows stress stops at extrude size 1024. Linux also runs 2048 and 4096.

| Suite, ms | Upstream | Fat LTO | Sculta Reins | Wins vs LTO |
|---|---:|---:|---:|---:|
| Windows · CLI ×22 | 474.326 | 261.505 | 166.413 | 22/22 |
| WSL2 · CLI ×22 | 32.377 | 27.902 | 18.698 | 17/22 |
| Windows · Horology ×7 | 226.203 | 153.085 | 82.097 | 7/7 |
| WSL2 · Horology ×7 | 61.159 | 53.142 | 28.187 | 7/7 |
| Windows · Stress ×5 | 270.459 | 207.579 | 113.295 | 5/5 |
| WSL2 · Stress ×7 | 161.321 | 140.093 | 57.284 | 7/7 |

WSL2 losses against LTO were `box`, `pipe`, `extrude`, `sweep` and `offset`. The differences were 3–23 microseconds. See the [Windows cases](data/windows/summary.csv), [WSL2 cases](data/wsl/summary.csv), [Windows trials](data/windows/raw.csv) and [WSL2 trials](data/wsl/raw.csv). A zero RSS in the Windows CLI logs means unavailable. The CSV hash field contains a prefix.

Ten large models use seven rounds and twelve watch parts use nine. Here each entry is the median suite total in milliseconds. Follow the numbers in the first column for samples.

| File system · parts | Upstream | Fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · [10](data/windows/ultra_complex.json) | 1121.576 | 942.684 | 436.974 |
| WSL2 · [10](data/wsl/ultra_complex.json) | 771.155 | 675.019 | 406.569 |
| WSL2 tmpfs · [10](data/wsl/tmpfs/ultra_complex.json) | 663.169 | 550.717 | 287.821 |
| Windows · [12](data/windows/demo_watch.json) | 274.684 | 153.393 | 89.871 |
| WSL2 · [12](data/wsl/demo_watch.json) | 115.009 | 112.362 | 99.670 |
| WSL2 tmpfs · [12](data/wsl/tmpfs/demo_watch.json) | 26.017 | 22.539 | 12.813 |

The WSL2 large-file run had coefficients of variation of 86.5–93.9%. Repeating on memory-backed tmpfs brought them below 2.5%. Keep both results. The latter excludes persistent storage.

A separate 10-pair library benchmark emitted 9,100,256 identical bytes for 30,000 boxes. In-memory reference → kernel medians were [47.408 → 3.477 ms on Windows](data/windows/box.json) and [46.312 → 2.447 ms under WSL2](data/wsl/box.json). This embeds a reference implementation, avoids CLI startup and changes the work done. Do not project the geometry-only ratio onto application performance. [WSL2 tmpfs repeat](data/wsl/tmpfs/box.json).

## 10.15 GiB and the cost of buffering

Eight large templates repeated three times produce 24 files per build. Null-device results are three-round medians. Disk entries are one run per build. Hashing each file happens outside the timer. A write can complete before storage synchronization. Disk order, caching and the virtual disk can dominate a single observation.

| Destination, seconds | Upstream | Fat LTO | Sculta Reins |
|---|---:|---:|---:|
| [Windows](data/windows/volume.json) · NUL | 33.828 | 30.246 | 10.853 |
| [WSL2](data/wsl/volume.json) · /dev/null | 24.484 | 19.987 | 9.462 |
| Windows · write | 37.367 | 34.490 | 29.264 |
| WSL2 · write | 28.985 | 23.767 | 14.516 |
| Windows · write + fsync | 50.958 | 48.370 | 30.114 |
| WSL2 · write + fsync | 32.264 | 85.329 | 73.144 |

The highest WSL2 peak RSS reported across the large jobs rose from 2,688 KiB to 767,616 KiB (about 750 MiB). These are per-process peaks. Whole-file buffering is a poor fit for many parallel workers. The WSL2 sync result was slower than upstream. Repeat it on the deployment disk before making a capacity decision.

### A memory limit changes the winner

In a [separate Windows trial](data/windows/bezel.json), the [plan](data/windows/bezel.toml) required an exact 24,031,723-byte output, at least 2% lower elapsed time and at most 10% more peak memory. We timed 17 rounds after two warmups.

| Program | Median | Peak working set | Decision |
|---|---:|---:|---|
| Upstream | 89.615 ms | 5,156 KiB | Reference |
| Upstream fat LTO | 75.154 ms | 4,000 KiB | **Selected for verification** |
| Sculta Reins before edits | 38.229 ms | 49,808 KiB | Over memory budget |
| Sculta Reins after edits | 30.942 ms | 27,564 KiB | Over memory budget |

The memory cap applies to this experiment. The application's functional acceptance policy had no such cap. A binary could therefore pass functional verification and still be rejected for this workload.

## Policy fixtures and kernel throughput

On Windows and WSL2, the clean fixture passed and all 36 predefined violations were rejected. The suite exercises syntax, manifests, protected inventories and proof coverage. Only the Reins outcomes are measured here. It does not establish an evasion probability or independently benchmark plain Cargo and Clippy.

Release throughput below uses 11-round medians. Each pair reads L3 checked → L3+ guarded. Higher is better. Both search paths use conditional moves. The L3+ implementation also interleaves four independent queries on a single thread. LZ paths can change the algorithm. The ratios do not isolate the cost of one bounds check.

| Workload | Windows | WSL2 |
|---|---:|---:|
| LZ encode · RLE, MB/s | 1593 → 2262 | 2319 → 2891 |
| LZ encode · JSON, MB/s | 566 → 775 | 751 → 991 |
| LZ encode · random, MB/s | 160 → 1205 | 209 → 1813 |
| LZ decode · RLE, MB/s | 1868 → 2016 | 4068 → 4699 |
| LZ decode · JSON, MB/s | 1170 → 1406 | 2377 → 3082 |
| LZ decode · random, MB/s | 6469 → 6502 | 25867 → 24436 |
| Gather 4K, M/s | 1511 → 2020 | 1688 → 2087 |
| Gather 64K, M/s | 982 → 1081 | 1323 → 1573 |
| CSR 32K × 4K, M/s | 1612 → 1936 | 2284 → 2510 |
| CSR 32K × 64K, M/s | 1251 → 1302 | 1477 → 1645 |
| Search 4K, Mq/s | 89.1 → 152.3 | 165.8 → 259.6 |
| Search 64K, Mq/s | 29.0 → 51.9 | 61.2 → 89.9 |

Random decode slowed on WSL2. The contract loop returned the same result with and without annotations. Throughput differences of +0.14% and −0.37% are too small to claim a gain. [Windows metrics](data/windows/metrics-050.txt) · [WSL2 metrics](data/wsl/metrics-050.txt) · [CLI metrics rerun](data/windows/metrics-051.txt).

A separate consumer fetched the published kernel and checked 100,006 integers plus malformed input. End-to-end medians for reference / checked / verified were [11.854 / 9.093 / 8.873 ms on Windows](data/windows/consumer.json) and [3.889 / 3.037 / 3.175 ms under WSL2](data/wsl/consumer.json). The checked version won the eight-use comparison on both platforms. Measure reuse and construction independently.

## Reproduce

Use the linked commits in trusted, adjacent checkouts with Rust, Python 3.11+, and a Linux C compiler for the meter. Start in the Reins repository. Use a new output directory each time.

```sh
cargo reins regression
cargo reins metrics
python -B -X utf8 docs/reproduce.py ../sculta-rattle ../sculta-reins ../results
```

[The driver](reproduce.py) delegates to Sculta's scripts. Add `--before PATH` pointing to both Release binaries from 525f4a1 to run the [paired comparison](paired.py). Add `--volume` explicitly for the large run, which needs ample free space and writes over 30 GiB across variants. For the memory screen copy the linked plan, place the binaries at the relative paths it specifies, create an empty `empty.txt` and capture the first program's stdout as binary `bezel.obj` using the listed arguments. Run `cargo reins bench bezel.toml --out result.json`.

See the [test commands](../tests/README.md) for the independent consumer. The data directory contains measurements with local paths and host identifiers removed. It cannot replace a fresh verification report.
