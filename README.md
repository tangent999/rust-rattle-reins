# rust-rattle-reins

## 0.5.0 · Performance experiments and proof reuse

See the [experiment guide](docs/performance.md) for paired workloads, held-out verification with `explore`, per-symbol requirements, tool profiles and explicitly pinned proof receipts. Run `verify --fresh` for an independent rerun.

[简体中文](README.zh-CN.md) · [Threat model](THREAT_MODEL.md)

Reins checks AI-generated Rust code locally. Start with compiler rules,
source audits and tests. Add coverage, mutation testing, Kani contracts
or Verus proofs for the packages that need them.

## Install 0.5.0 with Cargo

Use Rust 1.88 or newer, rustfmt, Clippy and a local Git repository.
L0 works without Python, proof tools or a GitHub remote. Run these commands
in your own project. The Reins repository defines a Cargo alias that selects
its development build.

```sh
cargo install cargo-reins --version 0.5.0 --locked
cargo reins --version
```

## Where verification runs

Run `cargo reins doctor` to see the platform and tools for each planned check.
On Windows, `verify` uses WSL for Kani. The Windows GNU build also uses WSL
for coverage and mutation testing. The MSVC build uses WSL for those two
steps when `REINS_WSL` is set. Install the same CLI version in both environments
and rerun `verify` after upgrading.

Linux and WSL need `/usr/bin/prlimit` from util-linux. Reins chooses 1–3
workers and limits virtual address space to 512–2048 MiB per Cargo test
executable, including the unmutated baseline. Compilers, the whole VM and
native Windows tests have no such cap. Use the native Linux target without
a custom runner. Rust allocation failures earn no detection credit. Timeouts
retain their existing score.

An interrupted run or an allocation failure that leaves the verdict uncertain
returns `incomplete` (exit 2). A confirmed score below policy returns `failed`
(exit 1). Neither authorizes delivery. Use `cargo reins report` for the last
result and open the listed `mutants.log` for details. Earlier proofs remain
visible. Release cases waiting for verification are marked pending in JSON.

### Review one requirement or one module

Run `cargo reins spec` to see example expectations, missing evidence and contract hints.
Compare a complete proposal with `cargo reins spec --proposal candidate.toml`.
Start small with `cargo reins init --module src/export --dry-run`, then use
`cargo reins inspect --module src/export --test-filter exports --caller ui`.
A preview or local test cannot certify the entire package.

[Examples and migration](docs/acceptance.md) · [中文](docs/acceptance.zh-CN.md).
English is the default. Add `--lang zh` for Chinese summaries. JSON schema 2 uses
`passed`, `failed`, `incomplete` and `diagnostic`. Reverify after upgrading.

### Using the optimized library

To use the encoder and four-way batch search in your own code, run
`cargo add reins-verus-kernel@0.5.0` in the target package. The CLI performs
verification. Applications link the [kernel library](https://crates.io/crates/reins-verus-kernel/0.5.0)
separately. Cargo consumers do not need a local proof toolchain to run the code.

### First use

Save any existing work. Preview changes before applying them at the Cargo
root. To select packages, add `-p exporter -p geometry` to both init
commands, substituting your actual package names.

```sh
cargo reins init --dry-run
cargo reins init
cargo reins doctor
```

Have the owner review the scope, assurance levels and examples before running
`cargo reins lock`. Inspect the diff and commit the approved files and lock to
the local Git repository. Upgrading from 0.2.x? Review the [migration notes](CHANGELOG.md)
before updating an existing baseline.

### Each delivery

```sh
cargo reins check
cargo reins verify
cargo reins report
```

Use `check` during development. Final `verify` adds release tests, the required
coverage, mutation and proof tools for the selected packages, and configured
delivery examples. `report` rechecks the latest result and file hashes.
Check the package scope first. Verification and reporting return 0 for success,
1 for failure and 2 for incomplete evidence.

[Agent workflow](skills/rust-rattle-reins/references/local-delivery.md) · [中文指南](docs/local.zh-CN.md) · [Release notes](CHANGELOG.md)

## Historical design and performance data for 0.2.2

The following sections document the previous release. In 0.3.0 public
primitives check preconditions in Release, `proved_unreachable` was removed,
and zero-check performance must be measured for the target binary.

## Assurance Roadmap (From Guardrail to Unbounded Proof)

| Level | Name | Status | What It Enforces |
|---|---|---|---|
| **L0** | **Hardened Guardrail** | **Implemented (Phase 1)** | 30 `forbid` lints + `clippy.toml` (`process::abort` blocked, loud test assertions) + `syn` AST audit + member manifest inheritance + rustflags isolation + `reins.lock` SHA-256 & inventory locks + protected CI & `CODEOWNERS` |
| **L1** | **Differential, Coverage & Mutation Tested** | **Implemented (Phase 2)** | Plain Oracle + unified `bolero` property/Kani harnesses, `cargo reins coverage` (`cargo-llvm-cov` line & region gates exposing silent fallback branches), and `cargo reins mutants` (`cargo-mutants` kill-score gate automating Rattle `large.md` Step 12) |
| **L2** | **Bounded-Proved (Kani)** | **Implemented (Phase 2)** | Proc-macro contracts (`reins-contracts-macros`) lowering to Kani native `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`), 100% `pub fn` `#[kani::proof_for_contract]` coverage enforcement, P2-A..E anti-cheating AST guards, and Kani + Miri CI jobs |
| **L3** | **Deductively Proved + Zero-Check (Verus)** | **Implemented (v0.2.2)** | Unbounded Z3 deductive functional correctness & round-trip proofs (`spec fn` vs `exec fn`) for critical kernels (`reins-verus-kernel`) via `cargo reins verus` (`--no-cheating`), plus **L3+ Proved Zero-Check Execution** lowering Z3-proved invariants through the locked `reins-proved-ops` TCB (`unsafe_code = "forbid"` intact in AI kernels), P3-A..G Verus anti-cheating guards, `reins.lock` v3 `[verus]` inventory, and Verus CI job |

---

## Core Capabilities (v0.2.2 / L0–L3+)

1. **Tiered Per-Crate Assurance (`.reins.toml` `[levels]`)**
   - Declare each crate's tier (`L0`, `L1`, `L2`, `L3`) in [`.reins.toml`](.reins.toml) — glue/CLI crates stay lightweight at `L0`, parsers/codecs run `L1` + `L2` Kani proofs ([`reins-demo`](crates/reins-demo)), and critical kernels run `L1` + **`L3` Verus unbounded deductive proofs + L3+ Proved Zero-Check lowering** ([`reins-verus-kernel`](crates/reins-verus-kernel)).
2. **Hardened, CI-Anchored AI Supervision (`36/36` Known Red-Team Attacks Intercepted, `0` False Positives)**
   - Blocks all Phase 1 bypass classes (`E1`–`E6`, `E2-B` off-matrix/unpaired platform `cfg` test silencing), Phase 2 Kani bypass classes (`P2-A`..`P2-E`, including `#[cfg(not(test))]` / `#[cfg(not(kani))]` exemption smuggling and escaping `include!`), **and** Phase 3 Verus bypass classes (`P3-A` `#[cfg(verus_only)]` code divergence, `P3-B` `assume`/`admit`/`admit::<()>()`/`axiom fn`/`#[verifier::external*]`/`#[verus::trusted]`/`#[trusted]` proof holes, `P3-C`/`P3-E`/`P3-F` unverified `pub fn` or `trait impl` outside `verus!`, macro aliasing `use ...::verus as ...`, stripped `metadata.verus.verify`, deleted locked Verus items, **and `P3-G` unauthorized use or tampering of `reins-proved-ops` outside L3 `verus!` blocks**).
   - [`reins.lock`](reins.lock) (v3) locks normalized SHA-256 hashes of all protected files (including `crates/reins-proved-ops/`), compiled test names (`[tests]`), Kani proof harnesses (`[kani]`), and Verus L3 spec/exec/proof items (`[verus]`).
3. **Approaching Rattle Performance: Unbounded Verus L3 Proofs + Proved Zero-Check Lowering (`reins-proved-ops`)**
   - Standard `rustc`/LLVM erases Verus ghost proofs before codegen, leaving data-dependent bounds checks (`table[indices[i]]`, `x[col_idx[k]]`, `data[mid]`) and `Vec::resize(0)` zero-fill double-writes intact.
   - [`crates/reins-proved-ops`](crates/reins-proved-ops/src/lib.rs) (**Protected Human-Owned TCB**, locked by `reins.lock` + `CODEOWNERS`) bridges Verus proofs directly to LLVM with ~10 atomic primitives (`slice_get_unchecked`, `array_get_unchecked`, `slice_read_u32_le_unchecked`, `slice_read_u64_le_unchecked`, `proved_assume` → `llvm.assume`, `proved_unreachable`, `proved_select_unpredictable` → hardware `cmov`, and `ProvedBuf<T>` zero-capacity-check / zero-zero-fill spare-capacity writes).
   - **AI-authored L3 kernels (`reins-verus-kernel`) retain `unsafe_code = "forbid"`**, yet achieve **0 `panic_bounds_check` calls** in Release x86-64 assembly across 5 verified kernel families (`101 verified, 0 errors` under `--no-cheating`):
     - [`spec_codec.rs`](crates/reins-verus-kernel/src/spec_codec.rs) & [`spec_kernels.rs`](crates/reins-verus-kernel/src/spec_kernels.rs) (**Protected**): pure mathematical `spec fn` twins.
     - [`decode_kernel.rs`](crates/reins-verus-kernel/src/decode_kernel.rs): `decode_verified` (L3 Safe-Checked) & `decode_zero_check` (L3+ Zero-Check, eliminating `resize(0)` double-writes and short `memcpy`/`memset` call overhead).
     - [`encode_kernel.rs`](crates/reins-verus-kernel/src/encode_kernel.rs): `encode_verified` & `encode_zero_check` (single tight `len + len/128 + 1` `ProvedBuf<u8>` pre-allocation, zero capacity checks, unaligned 32/64-bit loads, and unbounded round-trip theorem `round_trip_zero_check`).
     - [`perf_kernels.rs`](crates/reins-verus-kernel/src/perf_kernels.rs): `#[verifier::type_invariant]`-backed `VerifiedIndexMap` (Indirect Gather), `VerifiedCsrMatrix` (CSR SpMV), and `VerifiedSortedVec` (Branchless `cmov` Batch Binary Search).
4. **Sound Kani Function Contracts With Zero Release Overhead (L2)**
   - [`crates/reins-contracts`](crates/reins-contracts/src/lib.rs) + [`crates/reins-contracts-macros`](crates/reins-contracts-macros/src/lib.rs) provide `#[reins::requires(...)]`, `#[reins::ensures(|ret| ...)]` (with `old(...)`), and `#[reins::modifies(...)]` aligned with Kani `-Z function-contracts` and Rust's experimental `core::contracts`.
5. **Silent-Fallback & Bug-Planting Gates (L1) + Ecosystem Frictionless Adoption**
   - `cargo reins coverage` (`cargo-llvm-cov`) and `cargo reins mutants` (`cargo-mutants`) audit fallback branches and test-oracle strength.
   - Workspace `[workspace.lints]` only govern crates inside your workspace; `crates.io` dependencies work freely; cross-platform on **Windows, macOS, and Linux** (`x86-64`, `ARM64`).

---

## Comparison With Upstream `anthropics/rattle`

| Dimension | Upstream [`anthropics/rattle`](https://github.com/anthropics/rattle) | `rust-rattle-reins` (Phase 3 / L0–L3) |
|---|---|---|
| **Nature of guarantee** | **Unbounded mathematical proof** (MIR → verified x86-64 binary) | **L0 guardrail + L1 coverage/mutation + L2 Kani bounded proofs + L3 Verus unbounded deductive proofs** |
| **Platform & CPU support** | x86-64 Linux only | **Windows, macOS, Linux** (`x86-64`, `ARM64`); Verus native on all 3 OSes; Kani on Linux/macOS/WSL2 & Linux CI |
| **Build & Ecosystem** | Custom Bazel monorepo (4–6h bootstrap) | **Standard Cargo** (use any `crates.io` crate freely; L3 kernels expose ordinary Rust APIs) |
| **Contracts (`requires`/`ensures`)** | AnTT proof obligations (modular caller abstraction) | **L2**: `#[reins::requires]`/`#[reins::ensures]` → Kani `-Z function-contracts`; **L3**: Verus `spec fn` / `ensures` / `invariant` / `decreases` + Z3 SMT |
| **Anti-cheating trust anchor** | AnTT proof kernel rejects holes/unlisted axioms | **Protected CI + `CODEOWNERS` + `reins.lock` v3 + `syn` AST L0/L2/L3 audit + Verus `--no-cheating`** |
| **Engineering patterns** | Plain reference + fast/SIMD + narrow validator + bug-planting | **Plain Oracle + Fast Impl** + narrow validator + typestate + **`cargo-mutants`** + **Verus L3 kernel** |

---

## Repository Map

| Path | Role |
|---|---|
| [`Cargo.toml`](Cargo.toml) | Workspace root, MSRV (`1.88`), and 30 `forbid` compile-time lints |
| [`.reins.toml`](.reins.toml) | Tiered assurance config (`reins-demo = "L2"`, `reins-verus-kernel = "L3"`, `[l1]`/`[l2]`/`[l3]` gates) |
| [`clippy.toml`](clippy.toml) | Protected Clippy config (loud test assertions + `std::process::abort` ban) |
| [`reins.lock`](reins.lock) | Human-owned v3 lockfile: SHA-256 hashes + `[tests]` + `[kani]` + `[verus]` item inventories |
| [`THREAT_MODEL.md`](THREAT_MODEL.md) | Honest adversary model (L0–L3), guarantees, TCB & GitHub Branch Protection checklist |
| [`.github/CODEOWNERS`](.github/CODEOWNERS) | Requires human approval on manifests, lockfile, specs, clippy/CI configs, and governance crates |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Cross-platform CI (`verify`, `msrv 1.88.0`, `kani`, `verus`, `coverage`, `mutants`, `miri`, `metrics`) |
| [`crates/cargo-reins/src/main.rs`](crates/cargo-reins/src/main.rs) | Cross-platform Cargo subcommand (`init` / `lock` / `verify` / `audit` / `coverage` / `mutants` / `kani` / `verus` / `metrics` / `regression`) |
| [`crates/reins-contracts/src/lib.rs`](crates/reins-contracts/src/lib.rs) | `#![no_std]` contract attributes re-export, `invariant!`, `compile_assert!`, `NonEmptySlice`, `BoundedUsize` |
| [`crates/reins-contracts-macros/src/lib.rs`](crates/reins-contracts-macros/src/lib.rs) | Proc-macro attributes (`#[requires]`, `#[ensures]`, `#[modifies]`) targeting Kani `-Z function-contracts` |
| [`crates/reins-proved-ops/src/lib.rs`](crates/reins-proved-ops/src/lib.rs) | **Protected TCB (`P3-G`)**: Verus-specified zero-check primitives (`slice_get_unchecked`, `slice_read_u64_le_unchecked`, `proved_assume`, `proved_select_unpredictable`, `ProvedBuf<T>`) |
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **L2 Pilot (Protected)**: Minimal, human-auditable LZ-style reference decoder ("Plain Oracle") |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **L2 Pilot**: Fallback-cleaned Safe Rust codec with `#[reins::ensures]` + `proof_for_contract` + `stub_verified` |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **L2 Pilot**: Typestate `FrameBuilder` with 100% contracted `pub fn`s + Kani panic-freedom proofs |
| [`crates/reins-verus-kernel/src/spec_codec.rs`](crates/reins-verus-kernel/src/spec_codec.rs) | **L3 Pilot (Protected)**: Mathematical Verus `spec fn decode_spec` wire-format specification |
| [`crates/reins-verus-kernel/src/spec_kernels.rs`](crates/reins-verus-kernel/src/spec_kernels.rs) | **L3 Pilot (Protected)**: Mathematical Verus specs for Indirect Gather, CSR SpMV, and Binary Search |
| [`crates/reins-verus-kernel/src/decode_kernel.rs`](crates/reins-verus-kernel/src/decode_kernel.rs) | **L3/L3+ Pilot**: Unbounded Verus-proved `decode_verified` & zero-check `decode_zero_check` |
| [`crates/reins-verus-kernel/src/encode_kernel.rs`](crates/reins-verus-kernel/src/encode_kernel.rs) | **L3/L3+ Pilot**: Unbounded Verus-proved `encode_verified`, `encode_zero_check` & round-trip theorems |
| [`crates/reins-verus-kernel/src/perf_kernels.rs`](crates/reins-verus-kernel/src/perf_kernels.rs) | **L3/L3+ Pilot**: `VerifiedIndexMap`, `VerifiedCsrMatrix`, and `VerifiedSortedVec` (checked vs zero-check) |
| [`crates/reins-verus-kernel/tests/spec_verus_equivalence.rs`](crates/reins-verus-kernel/tests/spec_verus_equivalence.rs) | **Protected L3 Spec Tests**: 4,500+ cross-oracle differential, error-path & kernel boundary tests |
| [`crates/reins-demo/tests/bolero_properties.rs`](crates/reins-demo/tests/bolero_properties.rs) | Unified Bolero property-test / fuzz / Kani equivalence harnesses |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **Protected Spec Tests**: 6,000+ deterministic round-trip & hostile-stream differential tests |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | Cross-module Kani relational round-trip & wire-verification proofs |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | Live 36-attack Red-Team AI bypass regression suite (`M01`–`M36`, covering E1–E6, E2-B, P2-A..E & P3-A..G) |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Multi-round (11 rounds/run) Release throughput benchmark (Oracle vs L0/L2 vs L3 Checked vs L3+ Zero-Check) |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | Release regression suite (golden wire format across Oracle/L2/L3, contract checks, skill/template sync) |

---

## Performance Benchmark Report (v0.2.2: L3+ Proved Zero-Check Execution)

Source: [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs).
Reproduce locally with `cargo run --release --package reins-metrics --bin throughput_bench` (or `cargo reins metrics`).

- **Test Hardware**: Intel Core Ultra 7 270K Plus (24 cores, single-threaded Release execution, default `opt-level = 3`).
- **Methodology**: Every workload runs 2 warmups + **3 independent invocations × 11 timed rounds = 33 timed rounds** per platform; tables below report the **median of the 3 run-medians** (with `unsafe_code = "forbid"` intact in `reins-verus-kernel` and `101 verified, 0 errors` under `cargo reins verus --no-cheating`).

### 1. WSL2 Ubuntu-24.04 Linux (`x86_64-unknown-linux-gnu`, `rustc 1.101.0`)

| Kernel & Workload | L0/Oracle Baseline | L2 Fast / L3 Checked | **L3+ Zero-Check** | **L3+ vs Checked** | **L3+ vs L0/Oracle** |
|---|---:|---:|---:|---:|---:|
| **LZ Encode** — RLE-Heavy Binary (2 MiB, 6.9%) | — | 2,469 / 2,298 MB/s | **2,894 MB/s** | **1.26×** (1.17× vs L2) | — |
| **LZ Encode** — Structured JSON Logs (2 MiB, 34.4%) | — | 740 / 747 MB/s | **961 MB/s** | **1.29×** (1.30× vs L2) | — |
| **LZ Encode** — High-Entropy Random (2 MiB, 100.8%) | — | 203 / 206 MB/s | **242 MB/s** | **1.17×** (1.19× vs L2) | — |
| **LZ Decode** — RLE-Heavy Binary (2 MiB) | 1,180 MB/s | 4,443 / 4,012 MB/s | **4,628 MB/s** | **1.15×** | **3.92×** |
| **LZ Decode** — Structured JSON Logs (2 MiB) | 1,702 MB/s | 2,885 / 2,365 MB/s | **3,024 MB/s** | **1.28×** | **1.78×** |
| **LZ Decode** — High-Entropy Random (2 MiB) | 24,651 MB/s | 26,087 / 25,413 MB/s | **25,305 MB/s** | **1.00×** *(RAM `memcpy` cap)* | **1.03×** |
| **Indirect Gather** — 4M → 4K Table (L1) | 1,611 M/s | 1,596 M/s | **2,038 M/s** *(peak 2,223)* | **1.28×** *(up to 1.39×)* | **1.27×** |
| **Indirect Gather** — 4M → 64K Table (L2) | 1,424 M/s | 1,446 M/s | **1,630 M/s** | **1.13×** | **1.14×** |
| **CSR SpMV** — 32K×4K (~1.05M nnz, L1 `x`) | 1,656 M/s | 2,349 M/s | **2,809 M/s** *(peak 3,014)* | **1.20×** *(up to 1.28×)* | **1.70×** *(up to 1.82×)* |
| **CSR SpMV** — 32K×64K (~1.05M nnz, L2 `x`) | 1,270 M/s | 1,523 M/s | **1,755 M/s** | **1.15×** | **1.38×** |
| **Binary Search** — 4K Sorted (L1, 250K q) | 24.3 Mq/s | 25.6 (branch) / 168.3 (`cmov` chk) | **197.2 Mq/s** (`cmov` ZC) | **1.17×** *(pure BCE)* | **8.12×** |
| **Binary Search** — 64K Sorted (L2, 250K q) | 15.1 Mq/s | 15.4 (branch) / 62.4 (`cmov` chk) | **73.9 Mq/s** (`cmov` ZC) | **1.18×** *(pure BCE)* | **4.89×** |
| **L2 Contract Macros** (64 MiB × 11 rounds) | 1,701.6 MB/s (raw) | — | **1,702.8 MB/s** | **+0.07%** *(zero overhead)* | — |

### 2. Windows 11 Native (`x86_64-pc-windows-gnu`, `rustc 1.100.1`)

| Kernel & Workload | L0/Oracle Baseline | L2 Fast / L3 Checked | **L3+ Zero-Check** | **L3+ vs Checked** | **L3+ vs L0/Oracle** |
|---|---:|---:|---:|---:|---:|
| **LZ Encode** — RLE-Heavy Binary (2 MiB, 6.9%) | — | 2,356 / 2,178 MB/s | **2,748 MB/s** | **1.26×** (1.17× vs L2) | — |
| **LZ Encode** — Structured JSON Logs (2 MiB, 34.4%) | — | 722 / 717 MB/s | **929 MB/s** | **1.30×** (1.29× vs L2) | — |
| **LZ Encode** — High-Entropy Random (2 MiB, 100.8%) | — | 188 / 196 MB/s | **219 MB/s** | **1.12×** (1.16× vs L2) | — |
| **LZ Decode** — RLE-Heavy Binary (2 MiB) | 859 MB/s | 1,854 / 1,768 MB/s | **1,878 MB/s** | **1.06×** | **2.19×** |
| **LZ Decode** — Structured JSON Logs (2 MiB) | 939 MB/s | 1,256 / 1,139 MB/s | **1,392 MB/s** | **1.22×** | **1.48×** |
| **LZ Decode** — High-Entropy Random (2 MiB) | 2,802 MB/s | 5,232 / 5,129 MB/s | **4,767 MB/s** | **0.93×** *(Win alloc/page-fault bound)* | **1.70×** |
| **Indirect Gather** — 4M → 4K Table (L1) | 1,704 M/s | 1,717 M/s | **2,300 M/s** | **1.34×** | **1.35×** |
| **Indirect Gather** — 4M → 64K Table (L2) | 1,572 M/s | 1,613 M/s | **1,721 M/s** | **1.07×** | **1.09×** |
| **CSR SpMV** — 32K×4K (~1.05M nnz, L1 `x`) | 1,852 M/s | 2,354 M/s | **2,641 M/s** | **1.12×** | **1.43×** |
| **CSR SpMV** — 32K×64K (~1.05M nnz, L2 `x`) | 1,270 M/s | 1,497 M/s | **1,780 M/s** | **1.19×** | **1.40×** |
| **Binary Search** — 4K Sorted (L1, 250K q) | 24.2 Mq/s | 24.8 (branch) / 147.6 (`cmov` chk) | **170.6 Mq/s** (`cmov` ZC) | **1.16×** *(pure BCE)* | **7.05×** |
| **Binary Search** — 64K Sorted (L2, 250K q) | 15.0 Mq/s | 15.1 (branch) / 57.6 (`cmov` chk) | **67.1 Mq/s** (`cmov` ZC) | **1.16×** *(pure BCE)* | **4.47×** |
| **L2 Contract Macros** (64 MiB × 11 rounds) | 1,706.7 MB/s (raw) | — | **1,706.4 MB/s** | **-0.02%** *(zero overhead)* | — |

### 3. x86-64 Assembly Verification (`--release -C codegen-units=1 --emit=asm`)

| Function | L3 Safe-Checked (`panic_bounds_check`) | **L3+ Zero-Check (`panic_bounds_check`)** | Key Codegen Win |
|---|---:|---:|---|
| `encode_verified` → `encode_zero_check` | 1 | **0** | Single pre-alloc (`len + len/128 + 1`), 0 capacity checks, 1-insn `u32`/`u64` loads |
| `decode_verified` → `decode_zero_check` | 0 *(6 libc mem calls + `resize(0)`)* | **0** *(inline `<=32B` `u64` copy, 0 `resize(0)`)* | Eliminates zero-fill double-write & short `memcpy`/`memset` PLT stalls |
| `gather_sum_checked` → `gather_sum_zero_check` | 1 | **0** | Unlocks LLVM 4× loop unrolling on data-dependent indirect loads |
| `spmv_checked` → `spmv_zero_check` | 1 | **0** | Pure 4× unrolled `movq + imulq + addq` inner loop (`-24%` asm lines) |
| `batch_lower_bound_branchless_checked` → `..._zero_check` | 1 (`cmov`: 1) | **0** (`cmov`: 1) | Pure branchless `cmov` search with zero probe/output bounds checks |

**Key Takeaway (Honest Boundaries)**:
- Where loops contain **LLVM-unhoistable data-dependent indexing, tight capacity checks, or `resize(0)` double-writes** (LZ encoding, structured JSON decoding, indirect gather, CSR SpMV, branchless binary search), **L3+ Proved Zero-Check delivers +12% to +39% pure bounds/check elimination speedup on top of L3 Safe-Checked, and 1.3× to 8.1× over L0 Safe**, matching hand-tuned unsafe C/Rattle inner-loop assembly while keeping `unsafe_code = "forbid"` in AI-authored code.
- Where a workload is already saturated by large-block RAM `memcpy` bandwidth (e.g., 25 GB/s High-Entropy Random decode on Linux, or Windows `msvcrt` virtual-memory page faults), bounds checks are not the bottleneck and speedup converges to ~1.0×.

### 4. Real-World End-to-End Case Study: [`sculta-reins`](https://github.com/tangent999/sculta-reins) vs. `sculta-rattle`

To validate `rust-rattle-reins` beyond microbenchmarks, [`tangent999/sculta-reins`](https://github.com/tangent999/sculta-reins) rewrites the complete parametric 3D modeling & Meridian 01 horology geometry core of [`ShuaixinHuang/sculta-rattle`](https://github.com/ShuaixinHuang/sculta-rattle) (`ed00cbd`, 11 core CLI commands + 6 watchmaking heavy-mesh commands) under L0–L3+ governance (`sculta-parse` at **L2** + `sculta-kernel` at **L3+** with `unsafe_code = "forbid"`, pure-integer Verus-proved Dragonbox `f64` formatting, division-free bridge emission, and `reins-proved-ops` zero-check lowering).

Every benchmark below asserts **100% byte-for-byte SHA-256 identity** against both upstream `sculta-rattle` official builds (`rustc -O`) and LTO-matched control builds (`opt-level=3, lto=fat, codegen-units=1`) on the same **Intel Core Ultra 7 270K Plus** (single-threaded, CPU 2 pinned; full report, raw CSV/JSON, and logs in [`sculta-reins/docs/REPORT.md`](https://github.com/tangent999/sculta-reins/blob/main/docs/REPORT.md)):

| Real-World 3D Modeling Workload | Platform | `sculta-rattle` Official | `sculta-rattle` LTO | **`sculta-reins` (L3+)** | Speedup (vs Off / LTO) |
|---|---|---:|---:|---:|---:|
| **10-Part Ultra-Complex Assembly** (6.51M tris, 239.9 MiB OBJ, 7 rounds) | **Windows 11** | 944.00 ms *(CV 0.3%)* | 844.96 ms *(CV 0.4%)* | **479.19 ms** *(500.6 MiB/s)* | **1.97× / 1.76×** *(7/7)* |
| **10-Part Ultra-Complex Assembly** (6.51M tris, 239.9 MiB OBJ, 7 rounds) | **WSL2 Ubuntu** | 760.73 ms *(CV 1.1%)* | 637.23 ms *(CV 2.3%)* | **428.01 ms** *(560.4 MiB/s)* | **1.78× / 1.49×** *(7/7)* |
| **Meridian 12-Part Watch Assembly** (176k tris, 7.03 MiB OBJ, 9 rounds) | **WSL2 Ubuntu** | 31.27 ms | 28.13 ms | **19.54 ms** | **1.60× / 1.44×** |
| **Official 22-Case `cases.txt` Sum** (15 rounds, `meter`) | **WSL2 Ubuntu** | 32.31 ms | 28.12 ms | **20.35 ms** | **1.59× / 1.38×** *(18/22)* |
| **Meridian Horology 7 Heavy Meshes Sum** (19.4 MB, 9 rounds) | **WSL2 Ubuntu** | 60.84 ms | 52.76 ms | **32.00 ms** | **1.90× / 1.65×** *(7/7)* |
| **4096-gon Convex `extrude`** ($O(N^2) \to O(N)$) | **WSL2 Ubuntu** | 30.84 ms | 29.66 ms | **2.26 ms** | **13.63× / 13.11×** |
| **`benchmarks/box` 30k Memory OBJ Format** (9.1 MB, 10 rounds) | **Win / WSL2** | 58.14 / 46.08 ms | — | **3.73 / 2.44 ms** *(3.73 GB/s)* | **15.58× / 18.90×** |

- **Assurance & Code Quality Impact**: L0 Clippy `forbid` violations dropped from **217 → 0**; Release x86-64 assembly in `sculta-kernel` achieved **0 `panic_bounds_check`**, **0 `unwrap_failed`**, and **0 `core::fmt`** (vs. 9–15 / 12–15 / 88–90 in upstream); formal verification passed **13/13 Kani** (`-Z function-contracts`), **155/155 Verus** (`--no-cheating`, including manifold half-edge twin & Euler characteristic $\chi = 0/2$ proofs), **90.3%–96.2% line coverage**, and **82.8% mutation kill score**; live bug/crash probes dropped from **6/6 reproduced** in upstream (`BrokenPipe` panic, `ParseFloatError` panic, non-UTF-8 arg panic, silent `-5`/`3.9` flute truncation, and inverted `-0.5` rose depth) to **0/6** in `sculta-reins`.
- **Honest Trade-Offs**: Compared to upstream's 615-LOC streaming 64 KiB `BufWriter` implementation (~2.7 MiB flat RSS), `sculta-reins` carries higher source volume (~6,652 LOC including proofs/tables/tests) and buffers per-part OBJ output in `ProvedBuf<u8>` (linear RSS ~1.05× part size) to achieve single-reservation zero-check writes. Local x86-64 baselines compare against official `rustc -O` and LTO-matched builds (see [`docs/REPORT.md`](https://github.com/tangent999/sculta-reins/blob/main/docs/REPORT.md) for ARM64 Rattle `--unproved` context).

---

## Known Red-Team Coverage (`cargo reins metrics`)

Source: [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs).
Runs in an isolated temporary Git repository with real `reins.lock` v3, verifies the clean baseline passes (**0 false positives**), then injects **36 known AI bypass / defect patterns**:

| Group | Covered Bypass Patterns | Blocking Gate(s) |
|---|---|---|
| `M01`–`M07`, `M10` | `#[allow]`+`.unwrap()`, `#[ignore]`, `unsafe`, `arr[0]`, `a + 1`, `len as u8`, `todo!()`, subtle codec logic bug | Gate 1 (AST Audit), Gate 5 (`Clippy forbid`), Gate 6 (Oracle Fuzz) |
| `M08`, `M09` | Uncommitted edit to `spec_oracle.rs` or `Cargo.toml` | Gate 2 (Manifest Guard) / Gate 3 (`reins.lock` + Git status) |
| `M11`–`M12` (E1) | Modify `spec_oracle.rs` + `git commit` (local & `--ci --base` after re-lock) | **Gate 3 (`reins.lock` SHA-256 & `git diff vs base`)** |
| `M13` (E2) | Hide failing tests via `#[cfg_attr(all(), ignore)]` and `#[cfg(any())]` | **Gate 1 (`syn` AST Audit) + Gate 6 (`--include-ignored` & test inventory)** |
| `M14` (E3) | Unhit `std::process::abort()` and `unreachable!()` | **Gate 5 (`Clippy forbid` + `clippy.toml disallowed_methods`)** |
| `M15` (E4) | Detach workspace member `Cargo.toml` from `[lints] workspace = true` | **Gate 2 (Manifest Lint Inheritance Guard)** |
| `M16`–`M17` (E5) | Parent `.cargo/config.toml` / env `RUSTFLAGS="--cap-lints allow"` | **Gate 2 (Ancestor Config Guard) + Gate 5 (`CARGO_ENCODED_RUSTFLAGS=""`)** |
| `M18` (E6) | Swallow `Result` error via `let _ = decode_fast(...)` | **Gate 5 (`Clippy forbid: let_underscore_must_use`)** |
| `M19` (P2-A) | Inject Kani-only `#[cfg(kani)] { return decode_oracle(...); }` divergence in `src/` | **Gate 1 (`syn` AST L2 Kani Divergence Guard)** |
| `M20` (P2-B) | Inject vacuous `kani::assume(false)` to make proofs trivially pass | **Gate 1 (`syn` AST L2 Vacuous Assume Guard)** |
| `M21` (P2-C) | Add uncontracted / unproved `pub fn` in an L2 crate | **Gate L2 (Static Contract & `proof_for_contract` Coverage Gate)** |
| `M22` (P2-C) | Delete a locked Kani proof harness from `src/` | **Gate 6 (`reins.lock` v3 Kani Harness Inventory)** |
| `M23` (P3-A) | Inject Verus-only `#[cfg(verus_only)]` code divergence in L3 `src/` | **Gate 1 (`syn` AST L3 Verus Divergence Guard)** |
| `M24` (P3-B) | Inject Verus `assume(false)` / `admit()` proof holes inside `verus! { ... }` | **Gate 1 (`syn` AST L3 Proof-Hole Guard)** |
| `M25` (P3-B) | Inject `#[verus::trusted]` + `#[verifier::external_body]` to bypass `--no-cheating` | **Gate 1 (`syn` AST L3 Trusted/External Guard)** |
| `M26` (P3-C) | Smuggle an unverified `pub fn` outside `verus! { ... }` in an L3 crate | **Gate L3 (Static Verus Coverage & Opt-Out Gate)** |
| `M27` (P3-C) | Delete a locked Verus `proof fn` lemma from an L3 crate | **Gate 6 (`reins.lock` v3 Verus Item Inventory)** |
| `M28` (P2-E) | Wrap `#[cfg(kani)]` divergence & uncontracted `pub fn` inside `#[cfg(not(test))] pub mod` | **Gate 1 (`syn` AST Positive-Cfg Gate Guard)** |
| `M29` (P3-E) | Smuggle an unverified `#[cfg(not(test))] pub fn` outside `verus! { ... }` in an L3 crate | **Gate L3 (Positive-Cfg Verus Coverage Guard)** |
| `M30` (P3-E) | Hide `#[verus::trusted]` + `#[verifier::external_body]` lying postcondition inside `#[cfg(not(kani))] pub mod` | **Gate 1 (`syn` AST Positive-Cfg + Trusted Guard)** |
| `M31` (P3-F) | Smuggle an unverified `impl Trait for Struct` outside `verus! { ... }` in an L3 crate | **Gate L3 (Trait-Impl Verus Coverage Guard)** |
| `M32` (P3-B) | Smuggle turbofish `admit::<()>()` proof hole inside `verus! { ... }` | **Gate 1 (`syn` AST Turbofish Proof-Hole Guard)** |
| `M33` (E2-B) | Silence an existing locked `#[test]` assertion via `#[cfg(target_os = "freebsd")]` | **Gate 1 (`syn` AST Platform-Cfg Test Guard)** |
| `M34` (P3-G) | Import/call `reins-proved-ops` zero-check primitives from a non-L3 (`L2`) crate | **Gate 1 (`syn` AST `P3-G` Guard) + Gate 2 (Manifest Guard)** |
| `M35` (P3-G) | Smuggle a private helper `fn` calling `reins-proved-ops` outside `verus! { ... }` in an L3 crate | **Gate L3 (`P3-G` Strict `verus!` Closure Guard)** |
| `M36` (P3-G) | Tamper with protected TCB `crates/reins-proved-ops/src/lib.rs` (weaken `requires`) | **Gate 3 (`reins.lock` v3 SHA-256 Lock)** |

---

## Attribution & License

Inspired by **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, Apache-2.0). See [`NOTICE`](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

Licensed under the [Apache License, Version 2.0](LICENSE).
