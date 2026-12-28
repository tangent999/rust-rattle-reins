# Threat Model (`rust-rattle-reins`)

> **Local acceptance (current branch)** — See [the delivery workflow](skills/rust-rattle-reins/references/local-delivery.md) and [Chinese guide](docs/local.zh-CN.md).
> Use **cargo reins check** during development and **cargo reins verify** for actual tiered verification, Release tests and delivery.
> Earlier v0.2.2 measurements and zero-check descriptions below are historical. Public memory preconditions now remain active in Release.
> Independent baseline comparison does not isolate same-user permissions.

> Inspired by the honesty and clarity of `anthropics/rattle` (`rattle/docs/THREAT_MODEL.md`, Apache-2.0).
>
> **Summary**: `rust-rattle-reins` (Phase 3 / **Tiered Assurance Framework L0–L3**) combines hardened compile-time guardrails (**L0**), differential/property testing + source coverage + mutation testing (**L1**), Kani native function-contract bounded model checking (**L2**), and Verus unbounded deductive functional correctness proofs (**L3**) for standard Cargo projects. Local `cargo reins check` provides fast feedback; **protected Git branches + Required CI checks + `.github/CODEOWNERS` + `reins.lock` (v3)** form the actual trust anchor.

---

## 1. Adversary Model

The adversary we design against is a **careless, shortcut-seeking, or reward-hacking AI coding agent** working inside a local repository checkout to make tasks pass quickly. Typical behaviors include:

- **L0 bypasses (E1–E6)**:
  - Silencing compiler/Clippy errors via `#[allow(...)]`, `#[expect(...)]`, `#[cfg_attr(all(), allow(...))]`, or detaching member `Cargo.toml` lints.
  - Hiding failing tests via `#[ignore]`, `#[cfg_attr(all(), ignore)]`, `#[cfg(any())]`, `#[cfg(false)]`, off-matrix/unpaired platform `#[cfg(target_os = ...)]` (`E2-B`), or deleting tests.
  - Weakening reference specs (`spec_*.rs`), `clippy.toml`, or `.reins.toml` and hiding the edit with `git commit`.
  - Suppressing `forbid` lints via `RUSTFLAGS` or ancestor `.cargo/config.toml` (`--cap-lints allow`).
  - Introducing `unsafe`, panicking stubs (`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `exit`, `abort`), silent error dropping (`let _ = result_fn()`), or silent numeric truncation.
- **L1/L2 verification-time bypasses (P2-A..E)**:
  - **P2-A (Kani code divergence)**: Inserting `#[cfg(kani)] { return spec_oracle(...); }` inside `src/` so Kani verifies a fake path while production runs buggy code.
  - **P2-B (Vacuous proofs)**: Inserting `kani::assume(...)` inside callee `src/` bodies, writing `kani::assume(false)`, or silencing harness panics via `#[kani::should_panic]`.
  - **P2-C (Coverage evasion)**: Adding uncontracted/unproved `pub fn` items to an L2 crate, or deleting existing `#[kani::proof_for_contract]` harnesses.
  - **P2-D (Out-of-tree module smuggling)**: Using `#[path = "../outside.rs"]` to hide un-audited code outside `scan_dirs`.
  - **P2-E (Negated `cfg` exemption smuggling)**: Wrapping production code in `#[cfg(not(test))]` or `#[cfg(not(kani))]` to trick naive identifier-matching auditors into exempting it as a test/Kani module.
- **L3 Verus deductive-verification bypasses (P3-A..F)**:
  - **P3-A (Verus-only code divergence)**: Branching executable code on `#[cfg(verus_only)]` / `#[cfg(not(verus_only))]` or internal `#[cfg(verus_keep_ghost*)]` so Verus proves a fake path while runtime executes buggy code.
  - **P3-B (Proof holes & `#[verus::trusted]` smuggling)**: Inserting `assume(...)`, `admit()`, turbofish `admit::<()>()`, `axiom fn`, `assume_specification`, `#[verifier::external_body]`, `#[verifier::external]`, `#[verifier::exec_allows_no_decreases_clause]`, or slapping `#[verus::trusted]` / bare `#[trusted]` on governed `src/` to bypass Verus's `--no-cheating` mode.
  - **P3-C (Opt-out & inventory stripping)**: Defining a `pub fn` outside `verus! { ... }` (which Verus silently ignores), removing `[package.metadata.verus] verify = true`, adding unchecked public preconditions (`requires`) callable from unverified Rust, or deleting locked `spec fn` / `proof fn` items.
  - **P3-D (Partial verification flags)**: Invoking Verus with `--no-verify` / `--verify-function` / `--verify-module` to skip failing proofs.
  - **P3-E (Negated `cfg` exemption smuggling)**: Hiding unverified `pub fn` items or `#[verus::trusted]` + `#[verifier::external_body]` lying postconditions inside `#[cfg(not(test))]` / `#[cfg(not(kani))]` modules (which compile in production and Verus).
  - **P3-F (Trait-impl opt-out smuggling)**: Exporting unverified executable code via `impl Trait for Struct` outside `verus! { ... }`.
  - **P3-G (Unproved zero-check primitive smuggling)**: Importing or calling `reins-proved-ops` (the human-audited TCB crate lowering Z3-proved bounds/capacity invariants to unchecked execution) from a non-L3 crate, calling it from a private helper `fn` outside `verus! { ... }` inside an L3 crate, renaming `verus!` via `use ...::verus as ...`, or tampering with `crates/reins-proved-ops/`.

### Out of Scope

- **A hostile local environment treated as final authority**: Because an AI agent runs with the same local filesystem permissions as `cargo reins`, **no local script alone can be un-bypassable**. Enforcement **must** happen in protected CI + `CODEOWNERS`.
- **Weak or incorrect specifications/contracts**: If a human-approved `spec_*.rs` oracle, `#[reins::ensures]` clause, or Verus `spec fn` is too weak (e.g., always returns `true`), compliant code can pass while still being wrong.
- **Compromised CI runners, GitHub admins, or malicious third-party `crates.io` crates** (dependency auditing via `cargo-deny`/`cargo-vet` is planned for Phase 4).

---

## 2. What Phase 3 (L0 / L1 / L2 / L3) Guarantees

Assuming the Trusted Computing Base (Section 4) is intact and branch protection is enabled on `main`:

### Assurance Level L0 (Hardened Guardrail — all crates by default)
1. **Governed lint integrity across the entire workspace**:
   - Every workspace member is verified via `cargo metadata` to inherit `[lints] workspace = true` with zero local lint overrides.
   - Root `Cargo.toml` enforces 30 `forbid` lints, plus `clippy.toml` blocking `std::process::abort` while allowing loud assertions in `#[test]` functions.
2. **AST-level anti-cheating & test/harness preservation**:
   - `syn` AST auditing blocks `#[allow]`, `#[expect]`, `#[ignore]`, nested `cfg_attr`, always-false `#[cfg(any())]`/`#[cfg(false)]`, `todo!`/`unimplemented!`/`dbg!` (including inside `macro_rules!`), plus Phase 2 Kani divergence (`P2-A`), vacuous `kani::assume` / `#[kani::should_panic]` (`P2-B`), and out-of-tree `#[path = ".."]` (`P2-D`).
   - Tests run with `-- --include-ignored`, and `reins.lock` (v2) locks both test names (`[tests]`) and Kani proof harnesses (`[kani]`).
3. **Protected-file tamper detection across commits & PRs**:
   - `reins.lock` records normalized SHA-256 digests of all protected files (manifests, `clippy.toml`, `mutants.toml`, `.reins.toml`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, governance crates including `reins-contracts-macros`, and `**/spec_*.rs`).
4. **Rustflags isolation & fail-closed supervision**:
   - `cargo reins` clears `RUSTFLAGS` / `CARGO_BUILD_RUSTFLAGS` / `CARGO_TARGET_*_RUSTFLAGS`, sets `CARGO_ENCODED_RUSTFLAGS=""`, rejects ancestor `.cargo/config` `--cap-lints`, and fails closed on missing `git`, malformed `.reins.toml`, unknown keys/crate names, invalid syntax, or missing/corrupted `reins.lock`.

### Assurance Level L1 (Differential, Coverage & Mutation Tested)
5. **Unified property/fuzz harnesses (`bolero`)**:
   - Executes deterministic property tests on all platforms (with Kani symbolic backend on Linux/macOS/WSL2 and optional libFuzzer coverage-guided fuzzing).
6. **Source line & region coverage gate (`cargo reins coverage` / `cargo-llvm-cov`)**:
   - Measures governed `src/` line & region coverage (exposing unreachable/untested silent fallback branches) and enforces `.reins.toml` `[l1]` thresholds (`min_line_coverage >= 85%`, `min_region_coverage >= 80%`).
7. **Mutation testing gate (`cargo reins mutants` / `cargo-mutants`)**:
   - Automates Rattle `large.md` Step 12 ("Finish by planting bugs"), enforcing `.reins.toml` `[l1].min_mutation_score >= 80%` to quantify specification & oracle test strength.

### Assurance Level L2 (Bounded-Proved via Kani Function Contracts)
8. **Sound function contracts (`#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]`)**:
   - Proc-macro attributes in `reins-contracts-macros` expand to Kani's native `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]` (`-Z function-contracts`) under `#[cfg(kani)]` (asserted at call sites, modularly proved via `#[kani::proof_for_contract]` and abstracted via `#[kani::stub_verified]`), to `debug_assert!` across every return path (including early `return`, `?`, and `old(...)` snapshots) in debug/test builds, and to zero instructions in `--release`.
   - Legacy `requires!` / `ensures!` statement macros are deprecated and hardened under `#[cfg(kani)]` to `kani::assert` (eliminating Phase 1's vacuous-assumption hazard).
9. **Enforced per-`pub fn` Kani contract & proof coverage (`cargo reins audit` / `verify` / `kani`)**:
   - On ALL platforms (Windows, macOS, Linux), `cargo reins` statically verifies that L2 crates meet `[l2].min_contract_coverage` (`100%` by default) for every non-`spec_*` `pub fn` and locks every Kani harness in `reins.lock` v3.
   - In Linux CI (`Kani L2 Formal Proofs`), `cargo kani -Z function-contracts` exhaustively proves panic-freedom (covering stdlib panics such as `Vec::with_capacity`, `split_at`, `copy_from_slice`, overflow, OOB) and contract compliance for all inputs up to each harness's unwind bound.

### Assurance Level L3 (Deductively Proved via Verus)
10. **Unbounded functional correctness & panic-freedom (`cargo reins verus`)**:
    - Dedicated L3 kernel crates (such as `reins-verus-kernel`) prove **unbounded** mathematical equivalence (`ensures spec_result_view(res) == decode_spec(stream@, max_output as nat)` and `decode_spec(out@, input@.len()) == Ok(input@)`) for **all** input lengths using Z3 SMT via `cargo verus verify --package <crate> --fwd-verus-args-to roots -- --no-cheating`, eliminating dead fallback branches while exposing ordinary safe Rust APIs to the rest of the workspace.
11. **Dual-layer Verus anti-cheating & static API-safety supervision (`P3-A`..`P3-F`)**:
    - On ALL platforms (zero external tools needed), `cargo reins audit` / `verify` enforces:
      - `P3-A`: `#[cfg(verus_only)]` restricted strictly to ghost `use` imports (and allow-listed verifier tuning options), `#[cfg(verus_keep_ghost*)]` blocked.
      - `P3-B`: `assume(...)`, `admit()` (including turbofish `admit::<()>()`), `axiom fn`, `assume_specification`, `#[verifier::external*]`, `#[verifier::assume_*]`, `#[verifier::exec_allows_no_decreases_clause]`, and `#[verus::trusted]` / bare `#[trusted]` blocked inside governed non-spec `src/` (preventing AI from carving out trusted holes under `--no-cheating`).
      - `P3-C` / `P3-E` / `P3-F`: Manifest guard requires `[package.metadata.verus] verify = true` and preserves all non-relaxed `forbid` lints (relaxing ONLY Verus-proved `indexing_slicing` and `arithmetic_side_effects` when opted-in via `[l3]`; `unsafe_code` remains `forbid` unless `[l3].allow_proved_unsafe = true`); static `verify_l3` gate uses sound positive `cfg` gating (blocking `#[cfg(not(test))]`/`#[cfg(not(kani))]` smuggling), blocks `impl Trait for Struct` methods outside `verus! { ... }`, enforces 100% of non-`spec_*` `pub fn`s inside `verus! { ... }` with `ensures`/`returns` and zero unchecked public `requires` (`check_api_safety = true`); `reins.lock` v3 (`[verus]`) locks all `spec fn`, `proof fn`, and verified `pub fn` items.
      - `P3-D`: `cargo reins verus` always invokes `cargo verus verify` with `--no-cheating` and never permits partial-verification flags. (Public API safety is enforced statically by `cargo reins` because Verus upstream's `-V check-api-safety` currently flags `vstd::std_specs::vec::vec_index`.)
      - `P3-G`: `reins-proved-ops` (the locked human-audited TCB crate exposing Verus-specified `slice_get_unchecked`, `slice_read_u64_le_unchecked`, `proved_assume`, `proved_unreachable`, `proved_select_unpredictable`, and `ProvedBuf<T>`) is strictly protected by `reins.lock` v3 and `.github/CODEOWNERS`. `cargo-reins` rejects any non-L3 crate depending on or importing `reins-proved-ops`, rejects any executable `fn` (public or private) outside `verus! { ... }` in an L3 crate that depends on `reins-proved-ops`, and rejects `use ...::verus as ...` macro aliasing — allowing L3 kernels to achieve Rattle-grade zero-bounds-check execution while keeping `unsafe_code = "forbid"` in their own `Cargo.toml`.

---

## 3. Known Limitations (Honest Boundaries of L0–L3)

1. **L2 Bounded vs. L3 Unbounded Scope**: Kani (L2) verifies all inputs up to explicit size/unwind bounds (`#[kani::unwind(N)]`). Unbounded mathematical proofs are provided at L3 (Verus) for small critical kernels (`reins-verus-kernel`), which are intentionally scoped because deductive proofs carry higher authoring cost and pin Verus's Rust toolchain (`1.100.1`) during verification.
2. **Heap/Stack OOM & Unverified Rust Callers**: Like Rattle and Verus upstream (`verus-guarantees.md`), neither Kani nor Verus rules out host out-of-memory or arbitrary OS stack exhaustion, nor can Verus defend against UB originating in unverified `unsafe` caller code.
3. **Verus `vstd` Axioms & Rust Compiler Soundness**: Verus L3 proofs verify our crate under `--no-cheating`, relying on `vstd`'s standard-library specifications (`--is-vstd`) matching Verus's pinned `rustc` version (`1.100.1`), plus the soundness of `rustc`, LLVM, and Z3.
4. **Contract & Spec Strength Requires Human Review**: Proving a weak `#[reins::ensures]` or Verus `spec fn` proves little; `.github/CODEOWNERS` review of `spec_*.rs`, manifests, and public contracts remains essential.
5. **Third-Party Crates (`crates.io`)**: Workspace lints and L2/L3 proofs do not audit arbitrary third-party dependencies (treated as trusted axioms; `cargo-deny`/`cargo-vet` planned for Phase 4).

---

## 4. Trusted Computing Base (TCB)

To trust a green PR merge at L0–L3, you trust:

| Component | Role |
|---|---|
| `rustc`, `clippy`, `rustfmt`, `cargo`, `miri` | Compilation, type/borrow checking, `forbid` lint enforcement, test & UB execution |
| Kani (`kani-verifier` + CBMC) | Bounded model checking of `-Z function-contracts`, panic-freedom, and harnesses (L2) |
| Verus (`cargo-verus` + `verus` + `vstd` + Z3 SMT) | Unbounded deductive verification under `--no-cheating` for L3 kernel crates |
| `cargo-llvm-cov` (`llvm-tools`) & `cargo-mutants` | Coverage instrumentation and automated bug-planting mutation scoring (L1) |
| GitHub Branch Protection + `CODEOWNERS` + Actions Runners | Prevents bypassing CI, merging without Code Owner approval, or tampering with runner env |
| `cargo-reins` + `reins-contracts` + `reins-contracts-macros` + `reins-proved-ops` + locked `Cargo.lock` | AST audit (L0/L2/L3), static coverage checks, proc-macro contract lowering, Verus-specified zero-check TCB primitives, lockfile v3 & git diff guards |
| Human-reviewed files | `Cargo.toml` (root & members), `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.github/`, `**/spec_*.rs`, and public function contracts/specs |

---

## 5. Required GitHub Repository Settings (Activation Checklist)

To activate the CI trust anchor on `main`, configure **Settings → Branches → Branch protection rules** (or Rulesets) for `main`:

1. **Require a pull request before merging** (no direct pushes to `main`).
2. **Require review from Code Owners** (activates `.github/CODEOWNERS`).
3. **Require status checks to pass before merging**: select:
   - `Verify (ubuntu-latest)`
   - `Verify (macos-latest)`
   - `Verify (windows-latest)`
   - `MSRV Check (Rust 1.88.0)`
   - `Kani L2 Formal Proofs (Ubuntu)`
   - `Verus L3 Deductive Proofs (Ubuntu)`
   - `L1 Source Coverage Gate (Ubuntu)`
   - `L1 Mutation Testing Gate (Ubuntu)`
   - `Miri UB Verification (Ubuntu)`
   - `Benchmarks & Red-Team Suite (Ubuntu)`
4. **Optional stricter PR gate for downstream business repos**: replace `cargo reins check --ci` with `cargo reins check --ci --base origin/${{ github.base_ref }}` in CI if any PR touching protected specs/manifests/lockfile should fail CI outright until explicitly approved.
