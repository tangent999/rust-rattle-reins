# rust-rattle-reins

[简体中文](README.zh-CN.md) · [Quick start](#quick-start) · [Agent prompts](#agent-prompts) · [Core features](#core-features) · [Benchmarks](#benchmarks) · [Documentation](docs/README.md) · [crates.io](https://crates.io/crates/cargo-reins)

**Reins is a Cargo subcommand for verifying and optimizing AI-generated Rust.**

Choose one of four assurance levels (L0–L3) per package. Start with compiler restrictions and checks for skipped tests. Add Kani contracts or Verus proofs to critical functions. Run `cargo reins verify` to see which checks ran, where a failure occurred and which Release binaries passed.

## How it works

Suppose you ask a coding agent to speed up an exporter. The patch doubles throughput on valid inputs. It also overwrites the user's file before discovering that the last argument is invalid. Would your tests catch that?

1. **Specify the observable behavior.** Start with an existing file, pass an invalid argument and require exit code 1 with the file unchanged. Reins runs [this case](reins-acceptance.toml) against the binary you will ship.
2. **Keep the acceptance criteria under review.** You approve the policy, tests and specifications. The agent edits the implementation. Reins checks protected files and inventories of tests and proofs against `reins.lock` to catch changes such as disabling a lint or dropping a proof.
3. **Focus the proofs on the hot path.** Run ordinary checks across the application, add contracts to the parser and prove the inner loop against a mathematical specification. Compare output, wall time and peak memory on the same inputs.

Reins rejected **36 of 36 predefined violations** on both Windows and WSL2. In a separate Sculta case study, two edits cut export time for ten large models by **7.84% and 5.93%** in independent Windows runs. [See the controls, regressions and memory costs.](#benchmarks)

## Quick start

You'll need Git, Rust 1.88 or later, Clippy and rustfmt. The default level, L0, runs locally without CI, Python, Kani or Verus.

### Agent prompts

Install the CLI once. To ask a coding agent to speed up just the exporter, run the following commands from a terminal.

```sh
cargo install cargo-reins --locked
cargo reins prompt optimize --module src/export
```

Copy the English Markdown into your agent and add a concrete requirement. For example, “Export my 50 MB sample at least 10% faster. Keep the output byte-for-byte identical and leave the original file untouched on failure.”

| What you want the agent to do | Prompt command |
|---|---|
| Find and optimize bottlenecks across a project | `cargo reins prompt optimize` |
| Limit edits to one source file or directory | `cargo reins prompt optimize --module src/export` |
| Compare implementations of a known hot path | `cargo reins prompt performance` |
| Verify the existing project without editing it | `cargo reins prompt verify` |
| Build a new Rust project from your requirements | `cargo reins prompt develop` |
| Review AI changes and report findings | `cargo reins prompt review` |

Run `cargo reins prompt` to list the six templates. They work offline, even before `init`. **`cargo reins prompt verify` prints instructions. `cargo reins verify` runs the checks.** Generating text never edits the project or starts an agent. [See the templates](crates/cargo-reins/prompts/) or [set performance targets](docs/performance.md).

### Verify a new Cargo project

Run this outside the Reins checkout. The example uses the program Cargo creates for you. For an existing project, follow the [adoption guide](docs/local.md).

```sh
cargo new --bin --vcs git hello-reins
cd hello-reins
cargo reins init --dry-run
cargo reins init
```

Create `reins-acceptance.toml` next to `Cargo.toml`. The example pins stdout down to the trailing newline.

```toml
[[case]]
id = "greeting"
requirement = "Print the greeting followed by one LF"
bin = "hello-reins"
args = []
stdout = "Hello, world!\n"
```

Inspect the generated files, then record the baseline. Use `git add .` only in this new example. In a shared project, the owner or an authorized reviewer should approve and commit the baseline.

```sh
cargo reins doctor
cargo reins lock
git add .
git commit -m "Record the Reins baseline"
cargo reins verify
```

Look for `hello-reins`, successful `check` and `release-check` steps, and the path to the accepted executable.

**In `src/main.rs`, replace `Hello, world!` with `Hello, world?`.** Run `cargo test` and `cargo reins verify`. The empty test suite still passes, as does `cargo reins check`. Reins reports a stdout mismatch for `greeting`. Restore the exclamation mark and rerun `verify` with the same lock.

### Start with part of a workspace

```sh
cargo reins init -p exporter --dry-run
cargo reins inspect --module src/export --test-filter exports --caller ui
```

These commands are independent. The first previews adopting Reins for the `exporter` package. The second audits `src/export`, runs matching tests in its owner package and exercises the `ui` caller. Substitute your paths and package names. **Inspect a module during development. Verify the selected packages before shipping.** [Workspace examples](docs/acceptance.md)

## Core features

### Choose an assurance level per package

Set `[levels]` in [`.reins.toml`](.reins.toml). Unlisted packages in scope start at L0.

| Level | Typical use | What Reins checks |
|---|---|---|
| **L0** · Compiler and source checks | CLIs, application logic | Rust and Clippy `forbid` lints, syntax trees, Cargo settings, protected files and tests |
| **L1** · Test quality | Business rules, export pipelines | Line and region coverage, plus mutation testing to see whether tests detect deliberately introduced faults |
| **L2** · Bounded verification | Parsers, protocols, integer conversions | Kani checks function contracts over the input domain and loop bounds defined by each harness |
| **L3** · Deductive verification | Codecs, lookup tables, numeric kernels | Verus proves specified properties such as a codec round trip for arbitrary input lengths |

L2 and L3 build on L1 and use different proof methods. L3 runs without Kani by default. **L3+** describes an L3 kernel that uses [reviewed primitives](crates/reins-proved-ops/README.md) for performance. Set its level to `L3`.

### Catch shortcuts that can leave a green build

| Change | How Reins detects it | Tested cases |
|---|---|---|
| Suppress a lint or skip a failing test | Audit Rust syntax and the test inventory | M01, M02, M33 |
| Relax a member's lint settings or edit the reference implementation | Check manifest inheritance and protected file hashes | M08, M09, M15 |
| Run different code during verification or delete a proof | Check conditional compilation, contract coverage and proof inventories | M19, M21, M22, M27 |
| Skip a Verus obligation or use restricted primitives outside verified code | Check proof constructs, dependencies and macro boundaries | M24, M26, M34, M35 |

The [Windows](docs/data/windows/metrics-050.txt) and [WSL2](docs/data/wsl/metrics-050.txt) runs include a clean control and all 36 cases. An agent with write access to the verifier, baseline and reports can still alter the decision. [Protect the baseline independently](THREAT_MODEL.md).

### Optimize under a fixed specification

Consider batched binary search. [`VerifiedSortedVec`](crates/reins-verus-kernel/src/perf_kernels.rs) checks the ordering once at construction. Each search can reuse that invariant. Verus checks the result against the lower-bound specification, leaving you free to experiment with indexing and branching while keeping `unsafe` forbidden in the kernel.

Proofs alone don't remove runtime checks. The primitive implementations retain safety guards. Inspect the compiled function with `codegen` and measure the effect with `bench`. To use the existing search, codec or decimal routines, [add the kernel library](crates/reins-verus-kernel/README.md). You can call it without installing Verus.

## Benchmarks

One Intel Core Ultra 7 270K Plus, running Windows 11 and WSL2. Compare implementations within each row.

### Kernel throughput

Release builds, median of 11 rounds. Higher is better. Both implementations are verified. L3 uses ordinary checked operations and L3+ uses reviewed primitives.

| Workload | L3 | L3+ | Ratio |
|---|---:|---:|---:|
| Windows · 4K sorted batch search | 89.1 M queries/s | 152.3 M queries/s | **1.71×** |
| WSL2 · 4K sorted batch search | 165.8 M queries/s | 259.6 M queries/s | **1.57×** |
| WSL2 · Gather from a 4K table | 1.688 B reads/s | 2.087 B reads/s | 1.24× |
| WSL2 · LZ encode, JSON logs | 751 MB/s | 991 MB/s | 1.32× |
| WSL2 · LZ decode, random data | 25,867 MB/s | 24,436 MB/s | **0.94×** |

Both search implementations use conditional moves. L3+ also interleaves four queries on one thread. The codec algorithms differ too. These ratios measure the complete implementations. Random data decoded more slowly, so benchmark the input distribution you expect to serve.

### Sculta 3D modeling and OBJ export

[`sculta-rattle`](https://github.com/ShuaixinHuang/sculta-rattle/tree/ed00cbd2ae5e921eb0c152c94020c62ef10b4f7d) generates 3D models from command-line parameters. [`sculta-reins`](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3) reimplements its modeling and watchmaking operations in Rust. Reins checks the CLI at L1, the argument parser at L2 and the geometry kernel at L3. Both projects emit OBJ files.

**How long does it take to export a large assembly?** On Windows 11, the ten parts took 1.120 seconds with upstream's standard build, 0.938 seconds with fat LTO and 0.439 seconds with `sculta-reins`. All three produced byte-identical files.

- **Controls.** We compiled the same upstream source with `rustc -O` and again with `opt-level=3, lto=fat, codegen-units=1`. The latter matches the Release optimization settings of `sculta-reins`.
- **Environment.** Intel Core Ultra 7 270K Plus, Windows 11 and WSL2 on x86-64. CLI trials used logical CPU 2 and rotated program order. Timings include startup, modeling and OBJ output. Compare builds within each platform.
- **Reading the tables.** Divide the control time by the `sculta-reins` time. Paired ratios compare against upstream `-O` first and upstream LTO second. Values above 1 indicate a speedup. Values below 1 indicate a slowdown.

#### Assemblies and CLI workloads

| Workload (ms) | Platform | Upstream `-O` | Upstream LTO | `sculta-reins` | Speedup vs. `-O` / LTO | Wins vs. LTO |
|---|---|---:|---:|---:|---:|---:|
| 10-part assembly · 7 rounds | Windows 11 | 1,119.662 | 937.638 | 438.726 | **2.55× / 2.14×** | 7/7 |
| 10-part assembly · 7 rounds | WSL2 | 766.469 | 659.062 | 389.752 | **1.97× / 1.69×** | 7/7 |
| Meridian watch · 12 parts · 9 rounds | Windows 11 | 265.175 | 147.722 | 85.534 | **3.10× / 1.73×** | 9/9 |
| Meridian watch · 12 parts · 9 rounds | WSL2 | 29.733 | 26.139 | 16.721 | **1.78× / 1.56×** | 9/9 |
| 22 official CLI cases · 15 each | Windows 11 | 459.209 | 248.482 | 153.568 | **2.99× / 1.62×** | 22/22 |
| 22 official CLI cases · 15 each | WSL2 | 32.195 | 27.724 | 18.400 | **1.75× / 1.51×** | 17/22 |
| 7 horology meshes · 9 each | Windows 11 | 222.263 | 149.289 | 78.559 | **2.83× / 1.90×** | 7/7 |
| 7 horology meshes · 9 each | WSL2 | 61.124 | 52.483 | 28.028 | **2.18× / 1.87×** | 7/7 |

For the two assemblies, we timed each complete set of parts and took the median of the round totals. Wins count rounds. For the two case suites, we summed the per-case medians. Wins count cases faster than LTO.

- **Large assembly.** Ten parts including a torus, sphere, dial and gear produced 239.9 MiB of OBJ data. The files contain 2,998,924 faces, equivalent to 5,991,180 triangles. Throughput for `sculta-reins` was **546.7 MiB/s on Windows and 615.4 MiB/s on WSL2**. The coefficients of variation for full assembly time were 3.18% and 1.87%, respectively.
- **Meridian watch.** The 12 parts include a case, dial, gears and hairspring. Together they produced 7.03 MB, equivalent to 176,220 triangles. The seven separate high-density horology meshes totaled 19.42 MB.
- **[Official CLI cases](https://github.com/ShuaixinHuang/sculta-rattle/blob/ed00cbd2ae5e921eb0c152c94020c62ef10b4f7d/benchmarks/arm64/native/bench/cases.txt).** The aggregate speedup over LTO was 1.51× on WSL2. Five cases ran 0.6–12.7 microseconds slower than LTO on that platform, namely `frustum`, `pipe`, `extrude`, `sweep` and `offset`.

<details>
<summary>Individual timings for 22 official cases, 7 horology meshes and 3 stress tests</summary>

Times are medians in milliseconds. Each ratio divides the upstream LTO median by the `sculta-reins` median on the same platform. Bold ratios mark regressions. The additional stress tests ran for nine rounds each.

| Official CLI cases | Win LTO | Win Reins | Ratio | WSL2 LTO | WSL2 Reins | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| `box` | 10.0558 | 6.3692 | 1.579× | 0.3970 | 0.3935 | 1.009× |
| `frustum` | 9.9780 | 6.2913 | 1.586× | 0.4014 | 0.4020 | **0.999×** |
| `cylinder` | 10.0869 | 6.3664 | 1.584× | 0.4204 | 0.4168 | 1.009× |
| `cone` | 10.0602 | 6.3333 | 1.588× | 0.4057 | 0.4048 | 1.002× |
| `pipe` | 10.1579 | 6.4948 | 1.564× | 0.4704 | 0.4831 | **0.974×** |
| `sphere` | 10.5800 | 6.4700 | 1.635× | 0.7806 | 0.5780 | 1.351× |
| `torus` | 10.5803 | 6.5296 | 1.620× | 0.7957 | 0.5725 | 1.390× |
| `revolve` | 10.0648 | 6.3994 | 1.573× | 0.4398 | 0.4244 | 1.036× |
| `extrude` | 10.2723 | 6.5773 | 1.562× | 0.3931 | 0.3946 | **0.996×** |
| `sweep` | 10.3272 | 6.7201 | 1.537× | 0.3938 | 0.4047 | **0.973×** |
| `tolerance` | 10.1366 | 6.4920 | 1.561× | 0.4736 | 0.4729 | 1.001× |
| `torus_hi` | 18.3716 | 9.5652 | 1.921× | 6.2554 | 3.2891 | 1.902× |
| `sphere_hi` | 18.4370 | 10.1192 | 1.822× | 6.3686 | 3.2853 | 1.939× |
| `offset` | 10.0701 | 6.2577 | 1.609× | 0.3862 | 0.3917 | **0.986×** |
| `decimals` | 10.7471 | 6.6372 | 1.619× | 0.8975 | 0.6506 | 1.379× |
| `torus_md` | 11.3139 | 6.8200 | 1.659× | 1.3027 | 0.8465 | 1.539× |
| `sphere_md` | 11.3389 | 6.8184 | 1.663× | 1.3119 | 0.8246 | 1.591× |
| `cylinder_4k` | 12.1916 | 8.3278 | 1.464× | 1.7631 | 1.1276 | 1.564× |
| `cone_1k` | 10.4518 | 6.5287 | 1.601× | 0.6414 | 0.5827 | 1.101× |
| `pipe_2k` | 11.9106 | 7.6842 | 1.550× | 1.6895 | 1.0965 | 1.541× |
| `revolve_1k` | 10.7425 | 7.0440 | 1.525× | 0.9452 | 0.7091 | 1.333× |
| `ring_512x4` | 10.6065 | 6.7223 | 1.578× | 0.7906 | 0.6488 | 1.219× |

| Horology meshes | Win LTO | Win Reins | Ratio | WSL2 LTO | WSL2 Reins | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| `turn_hi` | 20.9508 | 10.1821 | 2.058× | 7.4231 | 3.7295 | 1.990× |
| `turn_fluted` | 21.6683 | 10.2555 | 2.113× | 7.6601 | 3.7920 | 2.020× |
| `rose_dial` | 35.7821 | 19.9258 | 1.796× | 15.3458 | 8.5986 | 1.785× |
| `gear_120t` | 20.1613 | 10.7760 | 1.871× | 6.9100 | 3.4793 | 1.986× |
| `arc_spiral` | 21.5391 | 10.9531 | 1.966× | 8.1416 | 4.4579 | 1.826× |
| `beam_bezier` | 15.8520 | 8.5908 | 1.845× | 4.3838 | 2.5018 | 1.752× |
| `ring_lathe` | 13.3352 | 7.8758 | 1.693× | 2.6189 | 1.4686 | 1.783× |

| Additional stress tests | Win LTO | Win Reins | Ratio | WSL2 LTO | WSL2 Reins | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| `torus_512x512` | 74.0855 | 33.4817 | 2.213× | 47.9643 | 25.5590 | 1.877× |
| `sphere_512x512` | 73.4616 | 34.3835 | 2.137× | 47.8215 | 25.4894 | 1.876× |
| `cylinder_64k` | 12.3213 | 8.3637 | 1.473× | 1.7745 | 1.1418 | 1.554× |

</details>

#### Convex polygon extrusion

The input size changes the cost of `extrude`. Upstream checks the other vertices against each edge, a quadratic convexity test. For 17 to 4,096 vertices, the [Sculta Reins parser](https://github.com/tangent999/sculta-reins/blob/e97b68d8214f6e05f29239048e4ff4fd715412c3/crates/sculta-parse/src/lib.rs#L202-L322) uses a linear scan of turn directions and winding. The table shows median time in milliseconds for the entire command over nine rounds.

| Sides | Platform | Upstream `-O` | Upstream LTO | `sculta-reins` | Speedup vs. `-O` / LTO |
|---|---|---:|---:|---:|---:|
| 512 | Windows 11 | 27.6016 | 18.1339 | 13.9585 | **1.98× / 1.30×** |
| 512 | WSL2 | 1.1255 | 1.0951 | 0.6527 | **1.72× / 1.68×** |
| 1,024 | Windows 11 | 36.3414 | 27.0763 | 21.5486 | **1.69× / 1.26×** |
| 1,024 | WSL2 | 2.7181 | 2.6844 | 0.8440 | **3.22× / 3.18×** |
| 2,048 | WSL2 | 8.4134 | 8.2482 | 1.2954 | **6.49× / 6.37×** |
| 4,096 | WSL2 | 29.9581 | 30.4988 | 2.1016 | **14.25× / 14.51×** |

The Windows harness stops at 1,024 sides because of command-line length limits. The **14.51×** speedup over LTO at 4,096 sides on WSL2 includes the algorithm change.

#### Batch export of 30,000 boxes

The [library benchmark](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3/docs/scripts/box-bench) runs the upstream reference implementation and the Reins kernel in one process. Times are medians of ten paired rounds. Both implementations emitted the same 9,100,256 bytes of OBJ data. In memory, the Reins kernel formatted **2.61 GB/s on Windows and 3.75 GB/s on WSL2**. This test excludes process startup and has no separate LTO control.

| 30,000 boxes (ms) | Platform | Reference | Reins kernel | Speedup | Wins |
|---|---|---:|---:|---:|---:|
| Format in memory | Windows 11 | 46.3282 | 3.4895 | **13.28×** | 10/10 |
| Format in memory | WSL2 | 46.1494 | 2.4296 | **18.99×** | 10/10 |
| Format and write a file | Windows 11 | 48.2057 | 5.8713 | **8.21×** | 10/10 |
| Format and write a file | WSL2 | 50.9253 | 5.4888 | **9.28×** | 10/10 |

#### Large exports across 24 files totaling 10.15 GiB

These figures come from a separate large-file run with the same binaries. The null device isolates generation and formatting from storage. The final pair of rows includes the wait for `fsync` after writing the files.

| Destination (s) | Platform | Upstream `-O` | Upstream LTO | `sculta-reins` | Speedup vs. `-O` / LTO |
|---|---|---:|---:|---:|---:|
| Null device · median of 3 | Windows 11 | 33.828 | 30.246 | 10.853 | **3.12× / 2.79×** |
| Null device · median of 3 | WSL2 | 24.484 | 19.987 | 9.462 | **2.59× / 2.11×** |
| File write · 1 run | Windows 11 | 37.367 | 34.490 | 29.264 | **1.28× / 1.18×** |
| File write · 1 run | WSL2 | 28.985 | 23.767 | 14.516 | **2.00× / 1.64×** |
| Write + fsync · 1 run | Windows 11 | 50.958 | 48.370 | 30.114 | **1.69× / 1.61×** |
| Write + fsync · 1 run | WSL2 | 32.264 | 85.329 | 73.144 | **0.44× / 1.17×** |

**Memory and storage can change the decision.** Buffering a whole part raised peak per-process RSS from about 2.6 MiB to 750 MiB on WSL2. Including synchronization also put the buffered build behind upstream `-O` in the single disk trial. Repeat this test on the intended storage device with a realistic memory budget.

In a [17-round Windows test of a watch bezel](docs/data/windows/bezel.json), `cargo reins bench` enforced a 10% limit on peak memory growth. The fastest build took 30.942 ms but used 27,564 KiB against a baseline of 5,156 KiB. Reins selected upstream fat LTO for verification at **75.154 ms and 4,000 KiB**.

#### Correctness and scope

Both platforms passed 22 official cases, 44 compatibility checks and seven horology cases. On each platform, all three builds matched the SHA-256 digests of [29 mesh files](docs/data/sculta-meshes.csv). The [Sculta verification record](docs/data/windows/sculta-verification.json) reports 13 successful Kani harnesses, 157 Verus checks and 91.5%–96.8% line coverage across the three application packages.

The upstream comparisons combine differences in algorithms, formatting, buffering and build settings. A separate comparison isolated two edits to `sculta-reins`, digit grouping and buffer preallocation. Large models took **7.84% and 5.93% less time** across two Windows runs, winning all 13 pairs in each. Watch parts went from 1.47% faster to 3.76% slower, with no consistent gain.

[Windows trials](docs/data/windows/sculta-repeat.csv) · [WSL2 trials](docs/data/wsl/sculta-repeat.csv) · [Windows large export](docs/data/windows/volume.json) · [WSL2 large export](docs/data/wsl/volume.json) · [Full report and reproduction steps](docs/benchmarks.md)

## Command reference

| Task | Commands |
|---|---|
| Check scope and tool availability | `cargo reins doctor` |
| Get quick feedback, verify a build and read its report | `cargo reins check` · `cargo reins verify` · `cargo reins report` |
| Review proposed changes to requirements | `cargo reins spec --proposal candidate.toml` |
| Run individual checks | `cargo reins coverage` · `cargo reins mutants` · `cargo reins kani` · `cargo reins verus` |
| Compare binaries or screen candidates within a budget | `cargo reins bench plan.toml` · `cargo reins explore plan.toml` |
| Reproduce policy tests and kernel benchmarks in this repository | `cargo reins metrics` |

Once the project has an approved baseline, try giving your agent this task.

> Optimize only the export module. Leave the approved baseline alone. Match output byte for byte and preserve the existing file on invalid input. Allow at most 10% more peak memory. Compare both Release binaries, run `cargo reins verify` and return the executable path, report and raw timings. Keep the original if the gain is inconclusive.

[All guides](docs/README.md) · [Performance workflow](docs/performance.md) · [Running tests](tests/README.md) · [Agent instructions](AGENTS.md)

## Attribution and license

Inspired by Anthropic's [Rattle](https://github.com/anthropics/rattle), Reins brings tiered verification and proof-guided optimization to standard Cargo projects. Reins contains no copied Rattle code and is independent of Anthropic PBC, which does not endorse it. See [NOTICE](NOTICE) and the [Apache-2.0 license](LICENSE).
