# Decide whether to keep an optimization

[简体中文](performance.zh-CN.md) · [All guides](README.md) · [Benchmark results](benchmarks.md)

A change can be faster and still be a poor fit. In the [Sculta memory experiment](data/windows/bezel.json), a 31 ms candidate beat a 90 ms baseline, but needed more than five times its peak working set. With a 10% memory growth limit, Reins selected a different program.

| Question | Command | What it tells you |
|---|---|---|
| How do two binaries compare? | `bench` and `compare` | Output agreement, timing variation and peak memory |
| Which candidate meets the budget and passes verification? | `explore` | A fresh verification result tied to the measured executable, or a reason to keep the baseline |
| Does this compiled function reference a particular check? | `codegen` | A finding about one symbol in one binary |

These optional commands use Python 3.11+ and its standard library. Run only trusted programs and workspaces. Build scripts and candidates execute with your permissions.

## Compare two Release binaries

Build both programs with the same compiler, target, features and optimization settings. Keep the original executable. Put a copy of each binary, a representative stdin file (`sample.in`) and reviewed stdout bytes (`sample.out`) next to `plan.toml`. On Windows, include `.exe` in both program paths.

```toml
build = "cargo build --release --locked"
input = "sample.in"
expected = "sample.out"
rounds = 11
warmup = 2
min_gain_pct = 5
max_rss_growth_pct = 10
threads = 1
seconds = 1800
max_candidates = 10
strategies = ["buffer", "layout"]

[[candidate]]
name = "original"
program = "./before"

[[candidate]]
name = "buffer"
program = "./after"
strategy = "buffer"
```

The first candidate is the reference. Paths are relative to the plan. The `build` field records how you built the programs. Run the build yourself before measuring.

```sh
cargo reins bench plan.toml --out run.json
cargo reins compare run.json
```

Use a fresh output path on every run. Each invocation starts in an empty directory, reads the supplied stdin and must exit successfully with exactly the expected stdout. Timing includes process startup and I/O. Check stderr and file behavior separately with [acceptance cases](acceptance.md).

### Read the decision

| Result | Interpretation |
|---|---|
| `eligible` | This workload met the time and memory requirements |
| `uncertain` | The absolute difference in medians is at most twice the sum of the two median absolute deviations (MADs) |
| `below_target` | The candidate missed the minimum percentage reduction in elapsed time |
| `over_memory_limit` | Peak memory exceeded the permitted growth |
| `missing_memory_measurement` | A required memory comparison could not be made |

Compare on one host. `max_kib` covers the direct process, using peak working set on Windows and `wait4` on Unix. Inspect `samples_ns` and `mad_ns` alongside the median. A bench winner still needs verification. Keep each run with its own control. `compare` expects compatible schema 3 measurements.

To separate setup cost from steady-state work, add `[[workload]]` entries named `construction` and `reuse` with their own `input`, `expected` and optional `args`. Workload arguments are appended to each program's arguments. Set `required = ["reuse"]` **before the first table** to require a gain on reuse as well as end-to-end execution. Every workload must return the expected bytes and satisfy the memory limit.

## Let an agent propose candidates

Give the agent a time budget and a list of permitted changes. Ask it to profile first and keep separate worktrees for each implementation. Reins measures the supplied programs. It never edits or merges them.

For `explore`, extend the plan in two places.

1. Insert the following block **before the first `[[candidate]]`**. Save an approved copy of `reins.lock` as `approved.lock`. Keep the second input out of tuning decisions. It must differ in content from `sample.in`.

```toml
baseline = "approved.lock"

[[workload]]
name = "holdout"
input = "reserved.in"
expected = "reserved.out"
```

2. Add `workspace = "../candidate"` and `bin = "exporter"` inside the **second** candidate table. Replace the example values with the actual checkout and binary name. Repeat for each alternative. To restrict edits, put `modules = ["src/export"]` and `base_commit` with the full Git commit ID at the top of the plan, before any tables.

```sh
cargo reins explore plan.toml --seal
cargo reins explore plan.toml --pin REVIEWED_DIGEST --out selection.json --require-gain
```

Read the `pin` from the first command and substitute it for `REVIEWED_DIGEST` after review. The digest covers the plan, external lock, selected programs and workload files. If a file changes, inspect it before accepting a different digest.

Reins checks outputs, then alternates reference and candidate runs. Both the end-to-end and holdout inputs must meet the target. Screening stops at the candidate or time limit. Full verification of finalists runs separately. Keep the existing executable unless the report says `verified_candidate` and the delivered file matches the measured hash. Keep the adjacent evidence directory.

With `--require-gain`, missing the performance goal returns 1. Without it, retaining the baseline can be a successful experiment. Missing evidence or a timeout can return 2. The thread setting configures Rayon, OpenMP and OpenBLAS. Review other threading, ignored files and whether the implementation actually uses its declared strategy.

## Inspect a compiled function

```sh
cargo reins codegen BINARY SYMBOL --require-no-direct-bounds --forbid allocation
```

Use the verified Release file and a symbol resolvable by LLVM tools or objdump. A matching direct reference fails the requested check. Missing or ambiguous symbols, undecodable instructions and unresolved transfers can return `unknown` (exit 2). An absent reference only describes this symbol. Branch, division, vector, zeroing and formatting counts are clues for profiling.

To make the bounds check part of acceptance, define `[[hotspot]]` with `bin` and `symbol` in `reins-acceptance.toml`. Add `forbid = ["overflow", "allocation", "reallocation"]` for extra requirements. Review the baseline change. The [Sculta report](benchmarks.md) includes two inconclusive inspections.

## Toolchains and proof reuse

`cargo reins setup` previews the selected tools, install commands and disk requirements. Use `--level L0` for the minimal profile and `--codegen` to request LLVM tools. Review the plan before `--apply`. Configure WSL separately. For Verus, supply a reviewed `--verus PATH_TO_CARGO_VERUS` with matching Rust, vstd and solver versions. Setup does not download Verus.

`cargo reins setup --rust 1.100.1 --run doctor` selects an installed profile for one child process without changing your default compiler. Set `CARGO_NET_OFFLINE=true` only when required dependencies and toolchains are already available.

Fresh proofs are the default. For local reuse, set `REINS_RECEIPTS` to an existing, access-controlled directory outside the project. Run `cargo reins verify --fresh`. Retain the numbered `report.json` and its logs. Have the owner independently approve its SHA-256 before running the following command.

```sh
cargo reins verify --reuse-proof PATH_TO_REPORT_JSON --proof-sha256 APPROVED_SHA256
```

An invalid digest blocks acceptance. Reuse requires original successful Kani or Verus steps, intact logs and matching inputs, packages, tools, workspace, build environment, CLI and offline dependency resolution. A cache miss reruns the proofs. Tests, coverage, mutation testing and delivery still run. CI never reuses proofs. Choose a fresh run when external state or ignored inputs could have changed.
