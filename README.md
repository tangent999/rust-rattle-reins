# rust-rattle-reins

[中文说明 (README.zh-CN.md)](README.zh-CN.md) | [Threat Model (THREAT_MODEL.md)](THREAT_MODEL.md)

**Tiered Assurance Framework (L0–L2) and CI-anchored supervision for AI-generated Rust — adapting the formal-engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) into standard, cross-platform Cargo/Rust.**

> **Positioning (Honest Scope)**: `rust-rattle-reins` brings Rattle's engineering discipline into standard Cargo in progressive **Assurance Levels**: **L0** hardened compile-time guardrails + AST/lock/CI anti-cheating, **L1** unified property testing (`bolero`) + source coverage (`cargo-llvm-cov`) + mutation testing (`cargo-mutants`), and **L2** bounded formal verification via Kani native function contracts (`#[reins::requires]` / `#[reins::ensures]` / `#[kani::proof_for_contract]`). Unbounded deductive proofs (**L3 / Verus**) are planned for Phase 3. Local `cargo reins verify` gives fast feedback; **protected CI + `.github/CODEOWNERS` + `reins.lock`** form the trust anchor. See [`THREAT_MODEL.md`](THREAT_MODEL.md).

---

## Assurance Roadmap (From Guardrail to Proof)

| Level | Name | Status | What It Enforces |
|---|---|---|---|
| **L0** | **Hardened Guardrail** | **Implemented (Phase 1)** | 30 `forbid` lints + `clippy.toml` (`process::abort` blocked, loud test assertions) + `syn` AST audit + member manifest inheritance + rustflags isolation + `reins.lock` SHA-256 & test/harness inventory + protected CI & `CODEOWNERS` |
| **L1** | **Differential, Coverage & Mutation Tested** | **Implemented (Phase 2)** | Plain Oracle + unified `bolero` property/Kani harnesses, `cargo reins coverage` (`cargo-llvm-cov` line & region gates exposing silent fallback branches), and `cargo reins mutants` (`cargo-mutants` kill-score gate automating Rattle `large.md` Step 12) |
| **L2** | **Bounded-Proved (Kani)** | **Implemented (Phase 2)** | Proc-macro contracts (`reins-contracts-macros`) lowering to Kani native `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`), 100% `pub fn` `#[kani::proof_for_contract]` coverage enforcement, P2-A..D anti-cheating AST guards, and Kani + Miri CI jobs |
| **L3** | **Deductively Proved (Verus)** | Planned (Phase 3) | Full unbounded functional correctness proofs for small critical kernels (`spec fn` vs `exec fn`), unlocking verified `unsafe`/SIMD |

---

## Core Capabilities (Phase 2 / L0–L2)

1. **Tiered Per-Crate Assurance (`.reins.toml` `[levels]`)**
   - Declare each crate's tier (`L0`, `L1`, `L2`, `L3`) in [`.reins.toml`](.reins.toml) — glue/CLI crates stay lightweight at `L0`, while critical parsers/codecs (like [`reins-demo`](crates/reins-demo)) enforce full `L1` + `L2` verification.
2. **Hardened, CI-Anchored AI Supervision (`22/22` Known Red-Team Attacks Intercepted, `0` False Positives)**
   - Blocks all Phase 1 bypass classes (`E1`–`E6`) **and** Phase 2 Kani-specific bypass classes (`P2-A` verification-time `#[cfg(kani)]` divergence in `src/`, `P2-B` vacuous `kani::assume` / `#[kani::should_panic]`, `P2-C` uncontracted `pub fn` or deleted Kani harnesses, `P2-D` out-of-tree `#[path = ".."]`).
   - [`reins.lock`](reins.lock) (v2) locks normalized SHA-256 hashes of all protected files, compiled test names (`[tests]`), and Kani proof harnesses (`[kani]`).
3. **Sound Kani Function Contracts With Zero Release Overhead**
   - [`crates/reins-contracts`](crates/reins-contracts/src/lib.rs) + [`crates/reins-contracts-macros`](crates/reins-contracts-macros/src/lib.rs) provide `#[reins::requires(...)]`, `#[reins::ensures(|ret| ...)]` (with `old(...)`), and `#[reins::modifies(...)]` aligned with Kani `-Z function-contracts` and Rust's experimental `core::contracts`:
     - Under `#[cfg(kani)]`: expands directly to `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (preconditions asserted at call sites, modularly proved via `#[kani::proof_for_contract]` and stubbed via `#[kani::stub_verified]`).
     - In debug/test builds: checks preconditions on entry and postconditions on **every** return path (including early `return` and `?`).
     - In `--release`: **~0% runtime overhead** (original body compiles verbatim).
4. **Silent-Fallback & Bug-Planting Gates (`L1`)**
   - `cargo reins coverage` (`cargo-llvm-cov`) measures governed `src/` line & region coverage to expose unreachable fallback branches.
   - `cargo reins mutants` (`cargo-mutants`) plants real bugs into `src/` to verify that Plain Oracle + Bolero tests actually kill subtle corruptions.
5. **Zero Friction With the Existing Rust Ecosystem**
   - Workspace `[workspace.lints]` only govern crates inside your workspace; `crates.io` dependencies work freely (see [`THREAT_MODEL.md`](THREAT_MODEL.md)).
   - Cross-platform on **Windows, macOS, and Linux** (`x86-64`, `ARM64`), MSRV **Rust 1.88+**.

---

## Comparison With Upstream `anthropics/rattle`

| Dimension | Upstream [`anthropics/rattle`](https://github.com/anthropics/rattle) | `rust-rattle-reins` (Phase 2 / L0–L2) |
|---|---|---|
| **Nature of guarantee** | **Unbounded mathematical proof** (MIR → verified x86-64 binary) | **L0 guardrail + L1 coverage/mutation + L2 Kani bounded contract proofs** (L3 Verus in Phase 3) |
| **Platform & CPU support** | x86-64 Linux only | **Windows, macOS, Linux** (`x86-64`, `ARM64`); Kani on Linux/macOS/WSL2 & Linux CI |
| **Build & Ecosystem** | Custom Bazel monorepo (4–6h bootstrap) | **Standard Cargo** (use any `crates.io` crate freely) |
| **Contracts (`requires`/`ensures`)** | AnTT proof obligations (modular caller abstraction) | **`#[reins::requires]`/`#[reins::ensures]` → Kani `-Z function-contracts`** (`proof_for_contract` + `stub_verified`) |
| **Anti-cheating trust anchor** | AnTT proof kernel rejects holes/unlisted axioms | **Protected CI + `CODEOWNERS` + `reins.lock` v2 + `syn` AST L0/L2 audit** |
| **Engineering patterns** | Plain reference + fast/SIMD + narrow validator + bug-planting | **Plain Oracle + Fast Impl** + narrow validator + typestate + **`cargo-mutants`** |

---

## Repository Map

| Path | Role |
|---|---|
| [`Cargo.toml`](Cargo.toml) | Workspace root, MSRV (`1.88`), and 30 `forbid` compile-time lints |
| [`.reins.toml`](.reins.toml) | Tiered assurance config (`reins-demo = "L2"`, `[l1]` coverage/mutants thresholds, `[l2]` contract coverage) |
| [`clippy.toml`](clippy.toml) | Protected Clippy config (loud test assertions + `std::process::abort` ban) |
| [`reins.lock`](reins.lock) | Human-owned v2 lockfile: SHA-256 hashes + `[tests]` + `[kani]` harness inventory |
| [`THREAT_MODEL.md`](THREAT_MODEL.md) | Honest adversary model (L0–L2), guarantees, TCB & GitHub Branch Protection checklist |
| [`.github/CODEOWNERS`](.github/CODEOWNERS) | Requires human approval on manifests, lockfile, specs, clippy/CI configs, and governance crates |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Cross-platform CI (`verify`, `msrv 1.88.0`, `kani`, `coverage`, `mutants`, `miri`, `metrics`) |
| [`crates/cargo-reins/src/main.rs`](crates/cargo-reins/src/main.rs) | Cross-platform Cargo subcommand (`init` / `lock` / `verify` / `audit` / `coverage` / `mutants` / `kani` / `metrics` / `regression`) |
| [`crates/reins-contracts/src/lib.rs`](crates/reins-contracts/src/lib.rs) | `#![no_std]` contract attributes re-export, `invariant!`, `compile_assert!`, `NonEmptySlice`, `BoundedUsize` |
| [`crates/reins-contracts-macros/src/lib.rs`](crates/reins-contracts-macros/src/lib.rs) | Proc-macro attributes (`#[requires]`, `#[ensures]`, `#[modifies]`) targeting Kani `-Z function-contracts` |
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **L2 Pilot (Protected)**: Minimal, human-auditable LZ-style reference decoder ("Plain Oracle") |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **L2 Pilot**: Fallback-cleaned Safe Rust codec with `#[reins::ensures]` + `proof_for_contract` + `stub_verified` |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **L2 Pilot**: Typestate `FrameBuilder` with 100% contracted `pub fn`s + Kani panic-freedom proofs |
| [`crates/reins-demo/tests/bolero_properties.rs`](crates/reins-demo/tests/bolero_properties.rs) | Unified Bolero property-test / fuzz / Kani equivalence harnesses |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **Protected Spec Tests**: 6,000+ deterministic round-trip & hostile-stream differential tests |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | Cross-module Kani relational round-trip & wire-verification proofs |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | Live 22-attack Red-Team AI bypass regression suite (`M01`–`M22`, covering E1–E6 & P2-A..D) |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Live Release throughput (MB/s) & zero-overhead contract benchmark |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | Release regression suite (golden wire format, contract checks, skill/template sync test) |

---

## Quick Start

Requires Rust **1.88+** (with `clippy` and `rustfmt`).

### Option 1: Adopt in ANY Existing Rust Project

```sh
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins

cd your-rust-project
cargo reins init          # Injects `forbid` lints, clippy.toml, .reins.toml, AGENTS.md, CLAUDE.md, and AI Skills
cargo reins lock          # Generates `reins.lock` (SHA-256 + test & Kani harness inventory)
git add -A && git commit -m "chore: initialize rust-rattle-reins"
cargo reins verify        # Run the fast L0 + static L2 supervision pipeline locally
```

### Option 2: Run All L0 / L1 / L2 Gates Inside This Repository

```sh
# 1. Fast cross-platform supervision (L0 + static L2 contract/harness coverage)
cargo reins verify

# 2. L1 source coverage gate (requires `llvm-tools-preview` + `cargo-llvm-cov`)
cargo reins coverage

# 3. L1 mutation testing gate (requires `cargo-mutants`)
cargo reins mutants

# 4. L2 Kani formal verification (Linux / macOS / WSL2; requires `kani-verifier`)
cargo reins kani

# 5. Live 22-attack Red-Team regression + Release throughput benchmark
cargo reins metrics

# 6. Release regression suite
cargo reins regression
```

---

## Known Red-Team Coverage (`cargo reins metrics`)

Source: [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs).
Runs in an isolated temporary Git repository with real `reins.lock` v2, verifies the clean baseline passes (**0 false positives**), then injects **22 known AI bypass / defect patterns**:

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
| `M22` (P2-C) | Delete a locked Kani proof harness from `src/` | **Gate 6 (`reins.lock` v2 Kani Harness Inventory)** |

---

## Attribution & License

Inspired by **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, Apache-2.0). See [`NOTICE`](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

Licensed under the [Apache License, Version 2.0](LICENSE).
