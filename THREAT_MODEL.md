# Threat Model (`rust-rattle-reins`)

> Inspired by the honesty and clarity of `anthropics/rattle` (`rattle/docs/THREAT_MODEL.md`, Apache-2.0).
>
> **Summary**: `rust-rattle-reins` (Phase 2 / **Tiered Assurance Framework L0–L2**) combines hardened compile-time guardrails (**L0**), differential/property testing + source coverage + mutation testing (**L1**), and Kani native function-contract bounded model checking (**L2**) for standard Cargo projects—while remaining honest that **L2 is bounded verification, not unbounded deductive proof** (planned for L3 / Verus in Phase 3). Local `cargo reins verify` provides fast feedback; **protected Git branches + Required CI checks + `.github/CODEOWNERS` + `reins.lock`** form the actual trust anchor.

---

## 1. Adversary Model

The adversary we design against is a **careless, shortcut-seeking, or reward-hacking AI coding agent** working inside a local repository checkout to make tasks pass quickly. Typical behaviors include:

- **L0 bypasses (E1–E6)**:
  - Silencing compiler/Clippy errors via `#[allow(...)]`, `#[expect(...)]`, `#[cfg_attr(all(), allow(...))]`, or detaching member `Cargo.toml` lints.
  - Hiding failing tests via `#[ignore]`, `#[cfg_attr(all(), ignore)]`, `#[cfg(any())]`, `#[cfg(false)]`, or deleting tests.
  - Weakening reference specs (`spec_*.rs`), `clippy.toml`, or `.reins.toml` and hiding the edit with `git commit`.
  - Suppressing `forbid` lints via `RUSTFLAGS` or ancestor `.cargo/config.toml` (`--cap-lints allow`).
  - Introducing `unsafe`, panicking stubs (`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `exit`, `abort`), silent error dropping (`let _ = result_fn()`), or silent numeric truncation.
- **L1/L2 verification-time bypasses (P2-A..D)**:
  - **P2-A (Kani code divergence)**: Inserting `#[cfg(kani)] { return spec_oracle(...); }` inside `src/` so Kani verifies a fake path while production runs buggy code.
  - **P2-B (Vacuous proofs)**: Inserting `kani::assume(...)` inside callee `src/` bodies, writing `kani::assume(false)`, or silencing harness panics via `#[kani::should_panic]`.
  - **P2-C (Coverage evasion)**: Adding uncontracted/unproved `pub fn` items to an L2 crate, or deleting existing `#[kani::proof_for_contract]` harnesses.
  - **P2-D (Out-of-tree module smuggling)**: Using `#[path = "../outside.rs"]` to hide un-audited code outside `scan_dirs`.

### Out of Scope

- **A hostile local environment treated as final authority**: Because an AI agent runs with the same local filesystem permissions as `cargo reins`, **no local script alone can be un-bypassable**. Enforcement **must** happen in protected CI + `CODEOWNERS`.
- **Weak or incorrect specifications/contracts**: If a human-approved `spec_*.rs` oracle or `#[reins::ensures]` clause is too weak (e.g., always returns `true`), compliant code can pass while still being wrong.
- **Unbounded input bugs beyond Kani unwind bounds** (addressed in Phase 3 via Verus L3).
- **Compromised CI runners, GitHub admins, or malicious third-party `crates.io` crates** (dependency auditing via `cargo-deny`/`cargo-vet` is planned for Phase 4).

---

## 2. What Phase 2 (L0 / L1 / L2) Guarantees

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
   - On ALL platforms (Windows, macOS, Linux), `cargo reins` statically verifies that L2 crates meet `[l2].min_contract_coverage` (`100%` by default) for every non-`spec_*` `pub fn` and locks every Kani harness in `reins.lock` v2.
   - In Linux CI (`Kani L2 Formal Proofs`), `cargo kani -Z function-contracts` exhaustively proves panic-freedom (covering stdlib panics such as `Vec::with_capacity`, `split_at`, `copy_from_slice`, overflow, OOB) and contract compliance for all inputs up to each harness's unwind bound.

---

## 3. Known Limitations (Honest Boundaries of L0–L2)

1. **Bounded vs. Unbounded Proofs**: Kani (L2) verifies all inputs up to explicit size/unwind bounds (`#[kani::unwind(N)]`). Bugs that only trigger at lengths larger than the bound (e.g., > `MAX_LITERAL_RUN = 128`) are covered by L1 differential tests/fuzzing/mutants, not yet mathematically proved for all `N` until Phase 3 (Verus / L3).
2. **Heap/Stack OOM**: Like Rattle, Kani models memory safety and arithmetic/slice panics, not host out-of-memory or arbitrary OS stack exhaustion.
3. **Contract Strength Requires Human Review**: Proving a weak `#[reins::ensures]` proves little; `.github/CODEOWNERS` review of specs and contracts remains essential.
4. **Third-Party Crates (`crates.io`)**: Workspace lints and L2 proofs do not audit third-party dependencies (treated as trusted axioms; `cargo-deny`/`cargo-vet` planned for Phase 4).

---

## 4. Trusted Computing Base (TCB)

To trust a green PR merge at L0–L2, you trust:

| Component | Role |
|---|---|
| `rustc`, `clippy`, `rustfmt`, `cargo`, `miri` | Compilation, type/borrow checking, `forbid` lint enforcement, test & UB execution |
| Kani (`kani-verifier` + CBMC) | Bounded model checking of `-Z function-contracts`, panic-freedom, and harnesses |
| `cargo-llvm-cov` (`llvm-tools`) & `cargo-mutants` | Coverage instrumentation and automated bug-planting mutation scoring |
| GitHub Branch Protection + `CODEOWNERS` + Actions Runners | Prevents bypassing CI, merging without Code Owner approval, or tampering with runner env |
| `cargo-reins` + `reins-contracts` + `reins-contracts-macros` + locked `Cargo.lock` | AST audit, L2 coverage check, proc-macro contract lowering, lockfile & git diff guards |
| Human-reviewed files | `Cargo.toml`, `clippy.toml`, `mutants.toml`, `.reins.toml`, `reins.lock`, `.github/`, `**/spec_*.rs`, and public function contracts |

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
   - `L1 Source Coverage Gate (Ubuntu)`
   - `L1 Mutation Testing Gate (Ubuntu)`
   - `Miri UB Verification (Ubuntu)`
   - `Benchmarks & Red-Team Suite (Ubuntu)`
4. **Optional stricter PR gate for downstream business repos**: replace `cargo reins verify --ci` with `cargo reins verify --ci --base origin/${{ github.base_ref }}` in CI if any PR touching protected specs/manifests/lockfile should fail CI outright until explicitly approved.
