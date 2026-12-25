# rust-rattle-reins

[中文说明 (README.zh-CN.md)](README.zh-CN.md) | [Threat Model (THREAT_MODEL.md)](THREAT_MODEL.md)

**Tiered Assurance Framework (L0–L3) and CI-anchored supervision for AI-generated Rust — adapting the formal-engineering workflow of Anthropic's [Rattle](https://github.com/anthropics/rattle) into standard, cross-platform Cargo/Rust.**

> **Positioning (Honest Scope)**: `rust-rattle-reins` brings Rattle's engineering discipline into standard Cargo in progressive **Assurance Levels**: **L0** hardened compile-time guardrails + AST/lock/CI anti-cheating, **L1** unified property testing (`bolero`) + source coverage (`cargo-llvm-cov`) + mutation testing (`cargo-mutants`), **L2** bounded formal verification via Kani native function contracts (`#[reins::requires]` / `#[reins::ensures]` / `#[kani::proof_for_contract]`), and **L3** unbounded deductive functional correctness proofs via **Verus** (`verus!`, `--no-cheating`) for small critical kernels. Local `cargo reins verify` gives fast feedback; **protected CI + `.github/CODEOWNERS` + `reins.lock` (v3)** form the trust anchor. See [`THREAT_MODEL.md`](THREAT_MODEL.md).

---

## Assurance Roadmap (From Guardrail to Unbounded Proof)

| Level | Name | Status | What It Enforces |
|---|---|---|---|
| **L0** | **Hardened Guardrail** | **Implemented (Phase 1)** | 30 `forbid` lints + `clippy.toml` (`process::abort` blocked, loud test assertions) + `syn` AST audit + member manifest inheritance + rustflags isolation + `reins.lock` SHA-256 & inventory locks + protected CI & `CODEOWNERS` |
| **L1** | **Differential, Coverage & Mutation Tested** | **Implemented (Phase 2)** | Plain Oracle + unified `bolero` property/Kani harnesses, `cargo reins coverage` (`cargo-llvm-cov` line & region gates exposing silent fallback branches), and `cargo reins mutants` (`cargo-mutants` kill-score gate automating Rattle `large.md` Step 12) |
| **L2** | **Bounded-Proved (Kani)** | **Implemented (Phase 2)** | Proc-macro contracts (`reins-contracts-macros`) lowering to Kani native `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`), 100% `pub fn` `#[kani::proof_for_contract]` coverage enforcement, P2-A..E anti-cheating AST guards, and Kani + Miri CI jobs |
| **L3** | **Deductively Proved (Verus)** | **Implemented (Phase 3)** | Unbounded Z3 deductive functional correctness & round-trip proofs (`spec fn` vs `exec fn`) for small critical kernels (`reins-verus-kernel`) via `cargo reins verus` (`--no-cheating`), P3-A..F Verus anti-cheating guards, static API-safety & `verus!` coverage gates, `reins.lock` v3 `[verus]` inventory, and Verus CI job |

---

## Core Capabilities (Phase 3 / L0–L3)

1. **Tiered Per-Crate Assurance (`.reins.toml` `[levels]`)**
   - Declare each crate's tier (`L0`, `L1`, `L2`, `L3`) in [`.reins.toml`](.reins.toml) — glue/CLI crates stay lightweight at `L0`, parsers/codecs run `L1` + `L2` Kani proofs ([`reins-demo`](crates/reins-demo)), and critical kernels run `L1` + **`L3` Verus unbounded deductive proofs** ([`reins-verus-kernel`](crates/reins-verus-kernel)).
2. **Hardened, CI-Anchored AI Supervision (`33/33` Known Red-Team Attacks Intercepted, `0` False Positives)**
   - Blocks all Phase 1 bypass classes (`E1`–`E6`, `E2-B` off-matrix/unpaired platform `cfg` test silencing), Phase 2 Kani bypass classes (`P2-A`..`P2-E`, including `#[cfg(not(test))]` / `#[cfg(not(kani))]` exemption smuggling), **and** Phase 3 Verus bypass classes (`P3-A` `#[cfg(verus_only)]` code divergence, `P3-B` `assume`/`admit`/`admit::<()>()`/`axiom fn`/`#[verifier::external*]`/`#[verus::trusted]`/`#[trusted]` proof holes, `P3-C`/`P3-E`/`P3-F` unverified `pub fn` or `trait impl` outside `verus!`, `#[cfg(not(test))]`/`#[cfg(not(kani))]` smuggling, stripped `metadata.verus.verify`, or deleted locked Verus specs/lemmas).
   - [`reins.lock`](reins.lock) (v3) locks normalized SHA-256 hashes of all protected files, compiled test names (`[tests]`), Kani proof harnesses (`[kani]`), and Verus L3 spec/exec/proof items (`[verus]`).
3. **Unbounded Verus L3 Deductive Proofs Inside Standard Cargo**
   - [`crates/reins-verus-kernel`](crates/reins-verus-kernel/src/lib.rs) adapts `anthropics/rattle/examples/zlib` into a standard Cargo crate verified by `cargo reins verus` (`cargo verus verify -- --no-cheating`):
     - [`spec_codec.rs`](crates/reins-verus-kernel/src/spec_codec.rs) (**Protected**): pure mathematical `spec fn decode_spec` twin.
     - [`decode_kernel.rs`](crates/reins-verus-kernel/src/decode_kernel.rs): proves `decode_verified(stream, max_output) == decode_spec(stream@, max_output)` for **all unbounded lengths** (covering RLE, non-overlapping, and exponential-doubling overlapping copies + all 3 error variants, with zero dead fallback branches).
     - [`encode_kernel.rs`](crates/reins-verus-kernel/src/encode_kernel.rs): separates an untrusted hash heuristic from a narrow verified emitter and proves the unbounded round-trip theorem `decode_verified(&encode_verified(input), input.len()) == Ok(input)` with zero `unsafe`, zero `assume`/`admit`, and zero `#[verus::trusted]`.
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
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **L2 Pilot (Protected)**: Minimal, human-auditable LZ-style reference decoder ("Plain Oracle") |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **L2 Pilot**: Fallback-cleaned Safe Rust codec with `#[reins::ensures]` + `proof_for_contract` + `stub_verified` |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **L2 Pilot**: Typestate `FrameBuilder` with 100% contracted `pub fn`s + Kani panic-freedom proofs |
| [`crates/reins-verus-kernel/src/spec_codec.rs`](crates/reins-verus-kernel/src/spec_codec.rs) | **L3 Pilot (Protected)**: Mathematical Verus `spec fn decode_spec` wire-format specification |
| [`crates/reins-verus-kernel/src/decode_kernel.rs`](crates/reins-verus-kernel/src/decode_kernel.rs) | **L3 Pilot**: Unbounded Verus-proved decoder (`decode_verified`, incl. RLE & exponential doubling proofs) |
| [`crates/reins-verus-kernel/src/encode_kernel.rs`](crates/reins-verus-kernel/src/encode_kernel.rs) | **L3 Pilot**: Unbounded Verus-proved encoder (`encode_verified`) & round-trip theorem (`round_trip_verified`) |
| [`crates/reins-verus-kernel/tests/spec_verus_equivalence.rs`](crates/reins-verus-kernel/tests/spec_verus_equivalence.rs) | **Protected L3 Spec Tests**: 4,500+ cross-oracle differential & error-path tests |
| [`crates/reins-demo/tests/bolero_properties.rs`](crates/reins-demo/tests/bolero_properties.rs) | Unified Bolero property-test / fuzz / Kani equivalence harnesses |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **Protected Spec Tests**: 6,000+ deterministic round-trip & hostile-stream differential tests |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | Cross-module Kani relational round-trip & wire-verification proofs |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | Live 33-attack Red-Team AI bypass regression suite (`M01`–`M33`, covering E1–E6, E2-B, P2-A..E & P3-A..F) |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Live Release throughput (MB/s: Oracle vs L2 vs L3 Verus) & zero-overhead contract benchmark |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | Release regression suite (golden wire format across Oracle/L2/L3, contract checks, skill/template sync) |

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

### Option 2: Run All L0 / L1 / L2 / L3 Gates Inside This Repository

```sh
# 1. Fast cross-platform supervision (L0 + static L2/L3 contract & Verus coverage)
cargo reins verify

# 2. L1 source coverage gate (requires `llvm-tools-preview` + `cargo-llvm-cov`)
cargo reins coverage

# 3. L1 mutation testing gate (requires `cargo-mutants`)
cargo reins mutants

# 4. L2 Kani formal verification (Linux / macOS / WSL2; requires `kani-verifier`)
cargo reins kani

# 5. L3 Verus unbounded deductive proofs (Windows / macOS / Linux; requires `cargo-verus`)
cargo reins verus

# 6. Live 33-attack Red-Team regression + Release throughput benchmark
cargo reins metrics

# 7. Release regression suite
cargo reins regression
```

---

## Known Red-Team Coverage (`cargo reins metrics`)

Source: [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs).
Runs in an isolated temporary Git repository with real `reins.lock` v3, verifies the clean baseline passes (**0 false positives**), then injects **33 known AI bypass / defect patterns**:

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

---

## Attribution & License

Inspired by **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, Apache-2.0). See [`NOTICE`](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

Licensed under the [Apache License, Version 2.0](LICENSE).
