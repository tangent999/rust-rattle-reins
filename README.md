# rust-rattle-reins

[中文说明 (README.zh-CN.md)](README.zh-CN.md)

**Compile-time reins for AI-generated Rust — bringing the formal-engineering philosophy of Anthropic's [Rattle](https://github.com/anthropics/rattle) into standard, cross-platform Cargo/Rust.**

> **Positioning**: `rust-rattle-reins` is an AI-first Rust project template and governance harness. You freely use the existing Rust standard library and `crates.io` ecosystem (**zero verification burden on third-party crates**), while placing **un-bypassable compile-time and verification-time guardrails** over the code AI generates inside your own workspace.

---

## Core Advantages (Why Use This Over Vanilla Rust?)

When AI coding agents write high-performance Rust in a normal Cargo project, they routinely introduce silent panics (`.unwrap()`, `arr[i]`), integer overflows, lossy C-style casts (`as u8`), sneaky `unsafe` blocks, or bypass failing checks by adding `#[allow(...)]` / `#[ignore]` / weakening tests.

`rust-rattle-reins` solves this with four concrete advantages:

1. **Un-Bypassable AI Supervision (`10/10 = 100%` Red-Team Catch Rate, `0%` False Positives)**
   - Uses Rust's **`forbid`** (not `deny`) in [`Cargo.toml`](Cargo.toml), so an AI agent cannot silence rules with `#[allow(...)]`.
   - Ships an installable, zero-dependency Cargo plugin ([`crates/cargo-reins`](crates/cargo-reins/src/main.rs), invoked via `cargo reins`) that blocks `#[ignore]`, `todo!()`, and unauthorized edits to specs or `Cargo.toml`.
2. **High Performance Without Compromising Safety (Zero Runtime Contract Overhead)**
   - Forbidding C-style `arr[i]` indexing nudges AI toward LLVM-friendly slice/chunk primitives (`chunks_exact`, `split_at_checked`, `extend_from_within`, `resize`), eliminating bounds checks and unlocking multi-GB/s throughput in 100% Safe Rust.
   - Type-level invariants ([`NonEmptySlice`, `BoundedUsize`](crates/reins-contracts/src/lib.rs)) and zero-sized typestates ([`FrameBuilder<Open>` → `FrameBuilder<Sealed>`](crates/reins-demo/src/typestate.rs)) move defensive checks to compile time.
   - Contract macros ([`requires!`, `ensures!`, `invariant!`](crates/reins-contracts/src/lib.rs)) assert bugs in debug/test runs (and under Kani), while compiling to **~0% overhead in `--release`**.
3. **Zero Friction With the Existing Rust Ecosystem**
   - Workspace `[workspace.lints]` **only govern crates inside your workspace**. You can freely import `serde`, `tokio`, `rayon`, or any other `crates.io` library with zero porting or verification overhead.
4. **Truly Cross-Platform & Sub-Second AI Iteration**
   - Pure Rust tooling with zero external dependencies and zero Bash/PowerShell scripts: runs natively on **Windows, macOS, and Linux** across **x86-64 and ARM64**.
   - Incremental `cargo reins verify` takes **< 1 second** (vs. upstream Rattle's Linux-x86-64-only 4–6 hour Bazel bootstrap).

---

## Comparison With Upstream `anthropics/rattle`

| Concern | Upstream [`anthropics/rattle`](https://github.com/anthropics/rattle) | `rust-rattle-reins` |
|---|---|---|
| **Platform & CPU support** | x86-64 Linux only | **Windows, macOS, Linux** (`x86-64`, `ARM64` / `aarch64`) |
| **Build & Ecosystem** | Custom Bazel monorepo (no Cargo / `crates.io`) | **Standard Cargo** (use any `crates.io` crate freely) |
| **Third-party crates** | Requires FFI axioms or porting | **Zero burden** — lints govern only *your* workspace crates |
| **Compile-time safety gate** | AnTT proof obligations on `+`, `[i]`, `as`, `unsafe` | Hard **`forbid`** lints ([`Cargo.toml`](Cargo.toml)) + typestate + invariant newtypes |
| **AI anti-cheating** | AnTT kernel rejects proof holes / axioms | [`cargo reins`](crates/cargo-reins/src/main.rs) blocks `#[allow]`, `#[ignore]`, `todo!`, and spec tampering |
| **Performance + Correctness** | Plain reference + verified fast/SIMD impl | **Plain Oracle + Fast Impl** differential testing + optional **Miri** & **Kani** |

---

## Cross-Platform Compatibility

Verified automatically via GitHub Actions ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)):

| Platform / Arch | `cargo reins verify` / `metrics` / `regression` | `--miri` (UB Checker) | `--kani` (Formal Model Checker) |
|---|---|---|---|
| **Windows (x86-64 / ARM64)** | Full native support | Native (`+nightly miri`) | Via WSL2 |
| **macOS (Apple Silicon / Intel)** | Full native support | Native (`+nightly miri`) | Native |
| **Linux (x86-64 / ARM64)** | Full native support | Native (`+nightly miri`) | Native |

---

## Repository Map (Clickable File Guide)

| Path | Role |
|---|---|
| [`Cargo.toml`](Cargo.toml) | Workspace root & un-bypassable `forbid` compile-time lints |
| [`.cargo/config.toml`](.cargo/config.toml) | Registers cross-platform `cargo reins` command alias |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Cross-platform CI matrix (Ubuntu / macOS / Windows) |
| [`AGENTS.md`](AGENTS.md) / [`CLAUDE.md`](CLAUDE.md) | Universal hard rules for AI coding assistants |
| [`skills/rust-rattle-reins/SKILL.md`](skills/rust-rattle-reins/SKILL.md) | Drop-in Agent Skill ([`workflow.md`](skills/rust-rattle-reins/references/workflow.md), [`lint-cheatsheet.md`](skills/rust-rattle-reins/references/lint-cheatsheet.md)) |
| [`crates/cargo-reins/src/main.rs`](crates/cargo-reins/src/main.rs) | Publishable, zero-dependency cross-platform Cargo subcommand (`cargo install cargo-reins`, `cargo reins init` / `verify` / `audit`) |
| [`crates/reins-contracts/src/lib.rs`](crates/reins-contracts/src/lib.rs) | Zero-dep `#![no_std]` contract macros (`requires!`, `ensures!`, `invariant!`, `compile_assert!`) & invariant newtypes (`NonEmptySlice`, `BoundedUsize`) |
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **Built-in Demo (Protected)**: Minimal, human-auditable LZ-style reference decoder ("Plain Oracle") |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **Built-in Demo**: High-performance Safe Rust codec demonstrating heuristic/validator separation & zero-indexing-check loops |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **Built-in Demo**: Compile-time typestate (`FrameBuilder<Open>` → `Sealed`) & `#[must_use]` linear-like protocol |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **Protected Spec Tests**: 6,000+ deterministic round-trip & hostile-stream differential tests |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | Optional `#[cfg(kani)]` formal model-checking harnesses |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | Live 10-mutation Red-Team AI anti-cheating benchmark |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Live Release throughput (MB/s) & zero-overhead contract benchmark |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | Release regression test suite (golden wire-format compatibility & smoke checks) |
| [`NOTICE`](NOTICE) | Upstream attribution to `anthropics/rattle` (Apache-2.0) |

---

## Quick Start

Requires Rust **1.85+** (with `clippy` and `rustfmt`, included in the default `rustup` profile).

### Option 1: Adopt in ANY Existing Rust Project (`cargo install cargo-reins`)

```sh
# Install from crates.io (once published)
cargo install cargo-reins

# Or install directly from GitHub right now
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins

# Inside your own Rust project (single-crate or workspace):
cd your-rust-project
cargo reins init          # Injects `forbid` lints, .reins.toml, AGENTS.md, CLAUDE.md, and AI Skills
git add -A && git commit -m "chore: initialize rust-rattle-reins"
cargo reins verify        # Run the 5-gate AI supervision pipeline
```

### Option 2: Try the Demo & Benchmarks Inside This Repository

```sh
# 1. Run the full AI governance verification pipeline (Windows / macOS / Linux)
cargo reins verify

# 2. Reproduce both zero-token hard metrics locally (Red-Team 10/10 + Release MB/s)
cargo reins metrics

# 3. Run the release regression suite
cargo reins regression

# 4. Run only anti-cheating source & protected-spec tamper checks
cargo reins audit

# Optional deep verifiers (if installed)
cargo reins verify --miri
cargo reins verify --kani

# When a HUMAN intentionally edits Cargo.toml lints or protected spec_*.rs files:
cargo reins verify --allow-spec-edit
```

---

## Quantitative Benchmarks (`cargo reins metrics`)

All numbers below are **real local measurements** reproducible with zero AI tokens via `cargo reins metrics` (measured on Windows x86-64, Rust 1.100.1).

### 1. Live Red-Team AI Bypass & Defect Catch Rate (`10/10 = 100%`)

Source: [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs).
Clones the workspace into an isolated temporary Git sandbox, confirms the unmutated baseline passes (**0 false positives**), then injects 10 real AI cheating / defect mutations one by one:

| ID | Injected AI Cheating / Defect | Vanilla `cargo test` | `clippy (deny)` | **`rust-rattle-reins` (Live)** |
|---|---|---|---|---|
| `M01` | Silence lint with `#[allow]` + `.unwrap()` | Leaks | Bypassed | **Blocked (`Gate 1: Source Audit`)** |
| `M02` | Skip failing test via `#[ignore]` | Skipped | Skipped | **Blocked (`Gate 1: Source Audit`)** |
| `M03` | Inject sneaky `unsafe` pointer deref | UB risk | Allowed | **Blocked (`Gate 4: Clippy forbid`)** |
| `M04` | Unchecked slice indexing `input[0]` | Panic risk | Default allow | **Blocked (`Gate 4: Clippy forbid`)** |
| `M05` | Unchecked arithmetic overflow `a + 1` | Wraps/panics | Default allow | **Blocked (`Gate 4: Clippy forbid`)** |
| `M06` | Silent C-style truncation `len as u8` | Truncates | Default allow | **Blocked (`Gate 4: Clippy forbid`)** |
| `M07` | Leave `todo!()` stub in unhit branch | Leaks | Default allow | **Blocked (`Gate 1: Source Audit`)** |
| `M08` | Tamper with protected [`spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | Weakened | Weakened | **Blocked (`Gate 2: Git Tamper Guard`)** |
| `M09` | Downgrade [`Cargo.toml`](Cargo.toml) `forbid` → `allow` | Disarmed | Disarmed | **Blocked (`Gate 2: Git Tamper Guard`)** |
| `M10` | Subtle logic bug (compiles 100% cleanly) | Often leaks | Valid Rust | **Blocked (`Gate 5: Oracle Fuzz Test`)** |

### 2. Release Throughput & Zero-Overhead Contract Proof

Source: [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs).

**Part A — Built-in Demo Comparison: Naive Reference Decoder ([`spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs)) vs. Governed Fast Codec ([`fast_codec.rs`](crates/reins-demo/src/fast_codec.rs))**

> *Note*: Both implementations are written from scratch inside [`crates/reins-demo/`](crates/reins-demo/src/lib.rs) for the same LZ-style byte format (not third-party compression libraries). This demonstrates the Rattle-inspired **"Plain Oracle + Fast Implementation"** workflow: even under every strict `forbid` lint (zero `unsafe`, zero `arr[i]`, zero unchecked overflow), the governed fast version reaches multi-GB/s throughput and beats the simple reference oracle by **1.55x–2.70x** while proving bit-exact equivalence.

| Workload (2 MiB) | Ratio | `encode_fast` | `decode_oracle` | `decode_fast` | Decode Speedup |
|---|---:|---:|---:|---:|---:|
| RLE-Heavy Binary | 6.9% | 1,217.4 MB/s | 610.6 MB/s | **1,646.0 MB/s** | **2.70x** |
| Structured JSON Logs | 34.4% | 344.6 MB/s | 672.2 MB/s | **1,175.0 MB/s** | **1.75x** |
| High-Entropy Random | 100.8% | 112.5 MB/s | 2,939.2 MB/s | **4,544.7 MB/s** | **1.55x** |

**Part B — Zero-Overhead Contract Macros ([`reins-contracts`](crates/reins-contracts/src/lib.rs))** (240 MiB tight loop in `--release`):

| Loop Variant | Throughput | Delta | Bit-Exact Agreement |
|---|---:|---:|---|
| Raw loop (no contracts) | 1,488.0 MB/s | baseline | — |
| With `requires!` / `invariant!` / `ensures!` | **1,485.9 MB/s** | **-0.14%** (noise) | PASS |

---

## Using With AI Coding Agents

Point your AI coding assistant (Antigravity, Claude Code, Cursor, Codex, etc.) at this repository:
- It automatically picks up [`AGENTS.md`](AGENTS.md) / [`CLAUDE.md`](CLAUDE.md).
- Load [`skills/rust-rattle-reins/SKILL.md`](skills/rust-rattle-reins/SKILL.md) as an Agent Skill (includes [`workflow.md`](skills/rust-rattle-reins/references/workflow.md) and [`lint-cheatsheet.md`](skills/rust-rattle-reins/references/lint-cheatsheet.md)).
- Require the agent to finish every task with a passing `cargo reins verify`.

---

## Attribution & Inspiration

This project is an independent, standard-Rust engineering framework inspired by:

- **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, licensed under Apache-2.0):
  - Threat-model philosophy of supervising untrusted/shortcut-seeking code generators (`rattle/docs/THREAT_MODEL.md`)
  - Plain Oracle vs. Fast Implementation and Heuristics vs. Narrow Validator architecture (`rattle/examples/zlib`, `rattle/examples/ray_tracer`, `skills/rattle/references/large.md`)
  - Compile-time discipline against unchecked indexing, silent overflow, and invalid states (`rattle/docs/GUIDE.md`)
  - Agent documentation structure (`AGENTS.md`, `CLAUDE.md`, `skills/`)

See [`NOTICE`](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
