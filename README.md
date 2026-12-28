# rust-rattle-reins

[简体中文](README.zh-CN.md) · [Quick start](#quick-start) · [Core features](#core-features) · [Benchmarks](#benchmarks) · [Documentation](docs/README.md) · [crates.io](https://crates.io/crates/cargo-reins)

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

### Verify a new Cargo project

Run this outside the Reins checkout. The example uses the program Cargo creates for you. For an existing project, follow the [adoption guide](docs/local.md).

```sh
cargo install cargo-reins --locked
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

### Sculta OBJ export

We built upstream Sculta twice, first with standard optimization and then with fat LTO. We compared both builds with [Sculta Reins](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3). All three produced identical output within each platform. Lower times are better.

| Workload | Upstream `-O` | Upstream fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · 22 CLI cases, sum of medians | 474.326 ms | 261.505 ms | **166.413 ms** |
| WSL2 · Same 22 cases | 32.377 ms | 27.902 ms | **18.698 ms** |
| Windows · 10 large models to files, median of 7 | 1,121.576 ms | 942.684 ms | **436.974 ms** |
| WSL2 · 10.15 GiB to null, median of 3 | 24.48 s | 19.99 s | **9.46 s** |
| WSL2 · 10.15 GiB to disk including sync, one run | **32.26 s** | 85.33 s | 73.14 s |

The gap to upstream includes algorithm, buffering and build differences. To isolate **digit grouping and buffer preallocation**, we also compared two revisions of Sculta Reins. The ten-model workload improved in all 13 pairs in each of two runs. Small watch parts went from 1.47% faster in the first run to 3.76% slower in the repeat.

**Memory changed the decision.** On WSL2, the highest per-process peak RSS in the large export rose from about 2.6 MiB to 750 MiB. In a separate Windows test with a 10% memory growth limit, `cargo reins bench` rejected the fastest program and selected upstream LTO for verification. [Methods, raw samples and reproduction steps](docs/benchmarks.md).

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
