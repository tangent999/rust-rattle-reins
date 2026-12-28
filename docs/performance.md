# Performance experiments and tool selection

[简体中文](performance.zh-CN.md) · [Guide index](README.md)

Use the installed CLI from the Cargo root. Only run plans and workspaces you trust.
Programs and build scripts run with your account's permissions. The optional commands
below use Python 3.11+ and its standard library. Ordinary L0 verification stays native.

## Start small

1. Save the original Release program, public API, inputs and exact expected stdout.
   Keep a second input for validation. Record the original commit and the approved
   external copy of `reins.lock`. Use separate worktrees for code variants.
2. Ask the agent for a budget and permitted changes. Profile first. Try less work,
   a better layout, buffer reuse and branching before proof-dependent operations.
   Use the same compiler, flags and machine. Preserve an unmodified reference,
   a checked implementation of the same algorithm and the verified implementation.
3. Build candidates. Store plans and evidence outside the worktrees. Preview with
   `cargo reins bench plan.toml --seal` and run
   `cargo reins bench plan.toml --out run.json`. Read `cargo reins compare run.json`.
   Input goes to stdin. Paths resolve from the plan. Each run uses an empty working
   directory. Add platform executable extensions where needed.

```toml
build = "cargo build --release --locked"
input = "training.in"
expected = "training.out"
baseline = "approved.lock"
rounds = 11
warmup = 2
seconds = 1800
max_candidates = 10
strategies = ["buffer", "layout"]
threads = 1
min_gain_pct = 5
max_rss_growth_pct = 10
# For explore only, uncomment both and supply a real 40/64 digit Git commit.
# modules = ["src/export"]
# base_commit = "..."
[[workload]]
name = "holdout"
input = "reserved.in"
expected = "reserved.out"
[[candidate]]
name = "original"
program = "./before"
[[candidate]]
name = "buffer"
program = "./after"
workspace = "../candidate"
bin = "exporter"
strategy = "buffer"
```

Add workload sections named `construction` and `reuse` with appropriate inputs,
expected bytes and optional `args` appended to every program's arguments. Those labels
describe the supplied program's operation. Every time includes process launch and I/O.
Use `required = ["reuse"]` at the top to require a gain there too. End-to-end timing
always counts. Every workload must produce the right bytes and meet any memory cap.
Peak KiB measures the direct process (Windows peak working set, Unix wait4 high water).
Compare only on the same host. Inspect median, range, raw samples and median absolute
deviation (MAD). A difference within twice the sum of MADs is uncertain.
Benchmark JSON schema 3 requires a measurement made with the same schema. Multiple compatible
reports keep their own paired controls. Do not merge measurement and proof claims.

## Let the agent screen variants

```sh
cargo reins explore plan.toml --seal
cargo reins explore plan.toml --pin REVIEWED_DIGEST --out selection.json --require-gain
```

Replace the digest with the reviewed `pin`. This covers the plan, operator's lock,
selected executables and input/expected files. Recheck changed plans with the owner.
The agent supplies variants. Reins never writes candidate code or merges a winner.
It enforces the strategy list, declared thread counts, optional Git change scope,
maximum candidate count and wall-time budget for screening. Thread settings reach
Rayon, OpenMP and OpenBLAS through environment variables. Other threading, ignored
files and semantic strategy use need separate review. Use process isolation when
those must be hard limits.

Each trial first checks all outputs, then alternates baseline and candidate order.
A distinct holdout is mandatory and must meet the gain threshold. Keep its content
out of tuning decisions. When the budget expires, incomplete trials are ineligible.
Complete trials are ranked by percentage saved. Full fresh verification of finalists
runs separately from the search budget. Each alternative needs a Git workspace,
a `bin` matching the delivered artifact and the same approved external lock.
The supervisor checks the exact measured binary hash. Keep the baseline unless the
report says `verified_candidate` and identifies the matching delivered file.
The output JSON and adjacent evidence directory record the decision and failures.
Exit 2 indicates missing evidence or timeout. Exit 1 indicates invalid baseline or,
with `--require-gain`, an unmet performance goal. Without that flag keeping the
baseline can be a successful experiment. Preserve the original file for rollback.

## Machine code

Run `cargo reins codegen BINARY SYMBOL --require-no-direct-bounds --forbid allocation`
on the delivered Release file with LLVM tools or objdump. In `reins-acceptance.toml`,
`[[hotspot]]` with `bin` and `symbol` requires the bounds check. Add
`forbid = ["overflow", "allocation", "reallocation"]` for extra requirements.
Found references fail that requirement. Missing, stripped or ambiguous symbols,
undecodable instructions and unresolved transfers can yield unknown (exit 2).
Absence of a direct reference only describes this symbol and binary. Branches,
division, vector registers, zeroing and formatting are hints. Keep mandatory
checks conservative. Static counts cannot establish speed or allocation totals.

## Setup and reuse

- `cargo reins doctor` lists scope, required steps, selection and actual tools.
  `cargo reins setup` previews the project combination, estimated working space,
  available disk, reuse, install commands and version-specific directory.
  Use `--level L0` for a minimal preview. Only use `--apply` with approval.
  Run `cargo reins setup --rust 1.100.1 --run doctor` in an installed profile.
  The child receives a local PATH and RUSTUP_TOOLCHAIN. Repeat with an older
  version to switch back. No global default changes. Set CARGO_NET_OFFLINE=true
  with dependencies and toolchains already installed for offline checks.
- Configure WSL separately for Linux gates. L2 needs Kani. L3 needs the matching
  reviewed Verus release (pass `--verus PATH_TO_CARGO_VERUS`). The supervisor
  does not automatically download Verus. Keep the matching vstd and solver.
  Use `--codegen` to request LLVM tools. Nightly/Miri remain optional.
- Fresh proofs are the default. For an explicitly trusted local verification,
  set REINS_RECEIPTS to an existing, permission-protected directory outside the
  project. Run `cargo reins verify --fresh` and retain the numbered report and logs.
  The owner must independently approve and retain the SHA-256 of that report.
  To reuse only that evidence, run `cargo reins verify --reuse-proof PATH_TO_REPORT_JSON
  --proof-sha256 APPROVED_SHA256` in the same environment. Never let an agent
  invent its own trusted digest. No CI reuse. A digest pins bytes, not identity.
- Only a successful original Kani/Verus step with intact log and matching inputs,
  selection, build environment, tools, workspace, CLI and offline dependency
  resolution is reused. Missing resolution or a cache miss reruns proofs.
  An invalid pin blocks acceptance. Tests, coverage, mutations and delivery always run.
  Mutable ignored inputs, external build state, unknown changes or untrusted writers
  require a fresh run. Report the source digest and every unverified assumption.
