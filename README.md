# rust-rattle-reins

[中文说明 (README.zh-CN.md)](README.zh-CN.md) | [Threat Model (THREAT_MODEL.md)](THREAT_MODEL.md)

**Assurance-level guardrails and CI-anchored supervision for AI-generated Rust — adapting the formal-engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) into standard, cross-platform Cargo/Rust.**

> **Positioning (Honest Scope)**: `rust-rattle-reins` is **not** a full mathematical proof assistant like Rattle/AnTT. Today (Phase 1 / **Assurance Level L0**) it provides a **hardened compile-time guardrail + AST/lockfile/CI anti-cheating supervisor + Plain Oracle differential testing** harness for standard Cargo projects, while keeping zero verification burden on `crates.io` dependencies. Local `cargo reins verify` gives fast feedback; **protected CI (`--ci --base`) + `.github/CODEOWNERS` + `reins.lock`** form the trust anchor. See [`THREAT_MODEL.md`](THREAT_MODEL.md) for what L0 guarantees and what it does not.

---

## Assurance Roadmap (From Guardrail to Proof)

| Level | Name | Status | What It Enforces |
|---|---|---|---|
| **L0** | **Hardened Guardrail** | **Implemented (Phase 1)** | Strict `forbid` lints + `clippy.toml` (`process::abort` blocked, test assertions fail loudly) + `syn` AST audit + member manifest inheritance + rustflags isolation + `reins.lock` SHA-256 & test inventory + protected CI `--ci --base` & `CODEOWNERS` |
| **L1** | **Differential & Mutation Tested** | Planned (Phase 2) | Plain Oracle differential fuzzing (`bolero`), branch coverage (`cargo-llvm-cov`) auditing fallback paths, and mutation score gates (`cargo-mutants`) |
| **L2** | **Bounded-Proved (Kani)** | Planned (Phase 2) | Proc-macro contracts targeting Kani native `#[kani::requires]` / `#[kani::proof_for_contract]`, proving panic-freedom and contract compliance on bounded inputs in CI |
| **L3** | **Deductively Proved (Verus)** | Planned (Phase 3) | Full functional correctness proofs for small critical kernels (`spec fn` vs `exec fn`), unlocking verified `unsafe`/SIMD |

---

## Core Capabilities (Phase 1 / L0)

When AI coding agents write high-performance Rust in a normal Cargo project, they routinely introduce panics (`.unwrap()`, `arr[i]`, `unreachable!`, `abort()`), integer overflows, lossy casts, silent error dropping (`let _ = res`), or bypass failing checks via `#[allow]`, `#[cfg_attr(all(), ignore)]`, `#[cfg(any())]`, detached member manifests, parent `.cargo/config.toml` `--cap-lints`, or committing edits to specs.

`rust-rattle-reins` addresses these with four concrete mechanisms:

1. **Hardened, CI-Anchored AI Supervision (`18/18` Known Red-Team Attacks Intercepted, `0` False Positives)**
   - Uses Rust's **`forbid`** (not `deny`) across 30 lints in [`Cargo.toml`](Cargo.toml) plus [`clippy.toml`](clippy.toml) (`disallowed-methods` blocking `std::process::abort`, while relaxing test-only `unwrap`/`expect`/`panic`/indexing so tests fail loudly).
   - Ships [`crates/cargo-reins`](crates/cargo-reins/src/main.rs) (`cargo reins`), performing `syn` AST auditing, `cargo metadata` member-manifest inheritance checks, ancestor `.cargo/config` & `CARGO_ENCODED_RUSTFLAGS=""` isolation, `reins.lock` SHA-256 + test-inventory checks, `-- --include-ignored` test execution, and fail-closed `--ci --base <ref>` PR diff checks backed by [`.github/CODEOWNERS`](.github/CODEOWNERS).
2. **High Performance Under Strict Safe Rust (Zero Release Contract Overhead)**
   - Forbidding C-style `arr[i]` indexing nudges AI toward LLVM-friendly slice/chunk primitives (`as_chunks::<8>()`, `split_at_checked`, `extend_from_within`, `resize`), achieving multi-GB/s throughput in 100% Safe Rust.
   - Type-level invariants ([`NonEmptySlice`, `BoundedUsize`](crates/reins-contracts/src/lib.rs)) and zero-sized typestates ([`FrameBuilder<Open>` → `FrameBuilder<Sealed>`](crates/reins-demo/src/typestate.rs)) move protocol checks to compile time.
   - Zero-dependency `#![no_std]` contract macros ([`requires!`, `ensures!`, `invariant!`](crates/reins-contracts/src/lib.rs)) assert bugs in debug/test runs while compiling to **~0% overhead in `--release`**.
3. **Zero Friction With the Existing Rust Ecosystem**
   - Workspace `[workspace.lints]` **only govern crates inside your workspace**. You can freely import `serde`, `tokio`, `rayon`, or any `crates.io` library (treated as trusted axioms — see [`THREAT_MODEL.md`](THREAT_MODEL.md)).
4. **Cross-Platform & Fast Iteration**
   - Runs natively on **Windows, macOS, and Linux** across **x86-64 and ARM64** (MSRV **Rust 1.88+**).

---

## Comparison With Upstream `anthropics/rattle`

| Dimension | Upstream [`anthropics/rattle`](https://github.com/anthropics/rattle) | `rust-rattle-reins` (Phase 1 / L0) |
|---|---|---|
| **Nature of guarantee** | **Mathematical proof** over all inputs (MIR → verified x86-64 binary) | **Hardened guardrail + sampled oracle testing** (formal proofs in Phases 2–3) |
| **Platform & CPU support** | x86-64 Linux only | **Windows, macOS, Linux** (`x86-64`, `ARM64`) |
| **Build & Ecosystem** | Custom Bazel monorepo (4–6h bootstrap) | **Standard Cargo** (use any `crates.io` crate freely) |
| **Indexing / `+` / `unsafe`** | Proof obligations; zero runtime checks after proof | Forbidden in workspace (`forbid` lints); safe slices/checked arithmetic |
| **Anti-cheating trust anchor** | AnTT proof kernel rejects holes/unlisted axioms | **Protected CI (`--ci --base`) + `CODEOWNERS` + `reins.lock` + `syn` AST audit** |
| **Engineering patterns** | Plain reference + fast/SIMD + narrow validator | **Plain Oracle + Fast Impl** + narrow validator + typestate |

---

## Repository Map

| Path | Role |
|---|---|
| [`Cargo.toml`](Cargo.toml) | Workspace root, MSRV (`1.88`), and 30 `forbid` compile-time lints |
| [`clippy.toml`](clippy.toml) | Protected Clippy config (loud test assertions + `std::process::abort` ban) |
| [`reins.lock`](reins.lock) | Human-owned SHA-256 lockfile for all protected files + baseline test inventory |
| [`THREAT_MODEL.md`](THREAT_MODEL.md) | Honest adversary model, L0 guarantees, known limitations, TCB & GitHub Branch Protection checklist |
| [`.github/CODEOWNERS`](.github/CODEOWNERS) | Requires human approval on manifests, lockfile, specs, clippy/CI configs, and governance crates |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Cross-platform CI (`--ci` verification, protected-file diff summary, MSRV `1.88.0`, live benchmarks & red-team suite) |
| [`.cargo/config.toml`](.cargo/config.toml) | Registers cross-platform `cargo reins` command alias |
| [`AGENTS.md`](AGENTS.md) / [`CLAUDE.md`](CLAUDE.md) | Universal hard rules for AI coding assistants |
| [`skills/rust-rattle-reins/SKILL.md`](skills/rust-rattle-reins/SKILL.md) | Drop-in Agent Skill ([`workflow.md`](skills/rust-rattle-reins/references/workflow.md), [`lint-cheatsheet.md`](skills/rust-rattle-reins/references/lint-cheatsheet.md)) |
| [`crates/cargo-reins/src/main.rs`](crates/cargo-reins/src/main.rs) | Cross-platform Cargo subcommand (`init` / `lock` / `verify` / `audit` / `metrics` / `regression`) |
| [`crates/reins-contracts/src/lib.rs`](crates/reins-contracts/src/lib.rs) | Zero-dep `#![no_std]` contract macros (`requires!`, `ensures!`, `invariant!`, `compile_assert!`) & invariant newtypes |
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **Built-in Demo (Protected)**: Minimal, human-auditable LZ-style reference decoder ("Plain Oracle") |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **Built-in Demo**: High-performance Safe Rust codec (heuristic/validator split & `as_chunks::<8>()` loops) |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **Built-in Demo**: Compile-time typestate (`FrameBuilder<Open>` → `Sealed`) |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **Protected Spec Tests**: 6,000+ deterministic round-trip & hostile-stream differential tests |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | Optional `#[cfg(kani)]` bounded model-checking harnesses |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | Live 18-attack Red-Team AI bypass regression suite (`M01`–`M18`, covering original 10 + E1–E6) |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Live Release throughput (MB/s) & zero-overhead contract benchmark |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | Release regression suite (golden wire format, smoke checks, skill/template sync test) |
| [`NOTICE`](NOTICE) | Upstream attribution to `anthropics/rattle` (Apache-2.0) |

---

## Quick Start

Requires Rust **1.88+** (with `clippy` and `rustfmt`, included in the default `rustup` profile).

### Option 1: Adopt in ANY Existing Rust Project (`cargo install cargo-reins`)

```sh
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins

cd your-rust-project
cargo reins init          # Injects `forbid` lints, clippy.toml, .reins.toml, AGENTS.md, CLAUDE.md, and AI Skills
cargo reins lock          # Generates `reins.lock` (SHA-256 protected-file lock + test inventory)
git add -A && git commit -m "chore: initialize rust-rattle-reins"
cargo reins verify        # Run the 6-gate supervision pipeline locally
```

Then configure `.github/CODEOWNERS` and Branch Protection on `main` (see [`THREAT_MODEL.md`](THREAT_MODEL.md#5-required-github-repository-settings-activation-checklist)) so CI enforces `cargo reins verify --ci --base origin/main` on every PR.

### Option 2: Run Verification & Benchmarks Inside This Repository

```sh
# 1. Run the full 6-gate supervision pipeline (Windows / macOS / Linux)
cargo reins verify

# 2. Enforce strict PR base-diff check (matches CI trust anchor)
cargo reins verify --ci --base origin/main

# 3. Reproduce both live metrics locally (18-attack Red-Team suite + Release MB/s)
cargo reins metrics

# 4. Run the release regression suite
cargo reins regression

# 5. When a HUMAN intentionally edits protected specs/manifests/lints:
cargo reins lock          # Recomputes `reins.lock` (requires CODEOWNERS approval on PR)
```

---

## Known Red-Team Coverage (`cargo reins metrics`)

Source: [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs).
Runs in an isolated temporary Git repository with real `reins.lock`, verifies the clean baseline passes (**0 false positives**), then injects **18 known AI bypass / defect patterns** (`M01`–`M10` original defects + `M11`–`M18` covering all 6 bypass classes E1–E6 discovered during adversarial review):

| Group | Covered Bypass Patterns | Blocking Gate(s) |
|---|---|---|
| `M01`–`M07`, `M10` | `#[allow]`+`.unwrap()`, `#[ignore]`, `unsafe`, `arr[0]`, `a + 1`, `len as u8`, `todo!()`, subtle codec logic bug | Gate 1 (AST Audit), Gate 5 (`Clippy forbid`), Gate 6 (Oracle Fuzz) |
| `M08`, `M09` | Uncommitted edit to `spec_oracle.rs` or `Cargo.toml` | Gate 2 (Manifest Guard) / Gate 3 (`reins.lock` + Git status) |
| `M11` (E1 local) | Modify `spec_oracle.rs` and hide via `git commit` | **Gate 3 (`reins.lock` SHA-256 mismatch)** |
| `M12` (E1 CI) | Modify `spec_oracle.rs` + re-lock `reins.lock` + `git commit` under `--ci --base` | **Gate 3 (`git diff vs base`)** |
| `M13` (E2) | Hide failing tests via `#[cfg_attr(all(), ignore)]` and `#[cfg(any())]` | **Gate 1 (`syn` AST Audit) + Gate 6 (`--include-ignored` & test inventory)** |
| `M14` (E3) | Unhit `std::process::abort()` and `unreachable!()` | **Gate 5 (`Clippy forbid` + `clippy.toml disallowed_methods`)** |
| `M15` (E4) | Detach workspace member `Cargo.toml` from `[lints] workspace = true` | **Gate 2 (Manifest Lint Inheritance Guard)** |
| `M16` (E5a) | Parent directory `.cargo/config.toml` with `rustflags = ["--cap-lints", "allow"]` | **Gate 2 (Ancestor Cargo Config Guard)** |
| `M17` (E5b) | Environment `RUSTFLAGS="--cap-lints allow"` with `.unwrap()` | **Gate 5 (`Clippy forbid` under `CARGO_ENCODED_RUSTFLAGS=""`)** |
| `M18` (E6) | Swallow `Result` error via `let _ = decode_fast(...)` | **Gate 5 (`Clippy forbid: let_underscore_must_use`)** |

> *Note*: This suite validates defense against known attack patterns (it is not an exhaustive security proof; see [`THREAT_MODEL.md`](THREAT_MODEL.md) for remaining boundaries such as stdlib-internal panics).

---

## Attribution & License

Inspired by **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, Apache-2.0). See [`NOTICE`](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

Licensed under the [Apache License, Version 2.0](LICENSE).
