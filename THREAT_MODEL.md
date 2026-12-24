# Threat Model (`rust-rattle-reins`)

> Inspired by the honesty and clarity of `anthropics/rattle` (`rattle/docs/THREAT_MODEL.md`, Apache-2.0).
>
> **Summary**: `rust-rattle-reins` (Phase 1 / **Assurance Level L0**) is a hardened compile-time and CI guardrail framework for AI-generated Rust—**not** a mathematical proof assistant. Local `cargo reins verify` provides fast feedback, while **protected Git branches + Required CI checks + `.github/CODEOWNERS` + `reins.lock`** form the actual trust anchor.

---

## 1. Adversary Model

The adversary we design against is a **careless, shortcut-seeking, or reward-hacking AI coding agent** working inside a local repository checkout to make tasks pass quickly. Typical behaviors include:

- Silencing compiler/Clippy errors via `#[allow(...)]`, `#[expect(...)]`, `#[cfg_attr(all(), allow(...))]`, or downgrading workspace/member `Cargo.toml` lints.
- Hiding failing tests via `#[ignore]`, `#[cfg_attr(all(), ignore)]`, `#[cfg(any())]`, `#[cfg(false)]`, or deleting/commenting out tests.
- Weakening reference specs (`spec_*.rs`), `clippy.toml`, or `.reins.toml` and hiding the edit with `git commit`.
- Suppressing `forbid` lints externally via `RUSTFLAGS` or an ancestor `.cargo/config.toml` (`--cap-lints allow`).
- Introducing unsafe code, panicking stubs (`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `exit`, `abort`), silent error discarding (`let _ = result_fn()`), or silent numeric truncation.

### Out of Scope

- **A hostile local environment treated as final authority**: Because an AI agent runs with the same local filesystem permissions as `cargo reins`, **no local script alone can be un-bypassable**. An agent with local write access can always pass `--allow-spec-edit`, edit `reins.lock`, or modify `cargo-reins` locally. Enforcement **must** happen in protected CI + `CODEOWNERS`.
- **Weak or incorrect specifications**: If a human-approved `spec_*.rs` oracle or test harness is underspecified (e.g., allows silent truncation or ignores errors), compliant code can satisfy the weak spec while still being wrong.
- **Compromised CI runners, GitHub admins, or third-party `crates.io` crates**.

---

## 2. What Phase 1 (L0) Guarantees

Assuming the Trusted Computing Base (Section 4) is intact and branch protection is enabled on `main`:

1. **Governed lint integrity across the entire workspace**:
   - Every workspace member is verified via `cargo metadata` to inherit `[lints] workspace = true` with zero local lint overrides.
   - Root `Cargo.toml` is verified to enforce the full `forbid` lint set (`unsafe_code`, `unused_must_use`, `unwrap_used`, `expect_used`, `panic`, `panic_in_result_fn`, `unwrap_in_result`, `unreachable`, `todo`, `unimplemented`, `dbg_macro`, `exit`, `get_unwrap`, `disallowed_methods`, `indexing_slicing`, `string_slice`, `arithmetic_side_effects`, `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap`, `cast_lossless`, `fn_to_numeric_cast`, `char_lit_as_u8`, `ptr_as_ptr`, `let_underscore_must_use`, `let_underscore_untyped`, `mem_forget`, `allow_attributes`, `float_cmp`, `large_stack_arrays`), plus `clippy.toml` blocking `std::process::abort`.
2. **AST-level anti-cheating & test preservation**:
   - `syn` AST auditing blocks `#[allow]`, `#[expect]`, `#[ignore]`, nested `cfg_attr(..., allow/expect/ignore)`, statically dead `#[cfg(any())]` / `#[cfg(false)]`, and `todo!`/`unimplemented!`/`dbg!` (including inside `macro_rules!`).
   - Tests run with `-- --include-ignored`, and `cargo test -- --list` is checked against the test inventory locked in `reins.lock` so existing tests cannot quietly disappear.
3. **Protected-file tamper detection across commits & PRs**:
   - `reins.lock` records normalized SHA-256 digests of all protected files (manifests, `clippy.toml`, `.reins.toml`, `.cargo/config.toml`, `rust-toolchain.toml`, `**/build.rs`, `.github/`, governance crates, and `**/spec_*.rs`), catching committed tampering locally and in CI.
   - CI runs `cargo reins verify --ci` (forbidding `--allow-spec-edit` and verifying `reins.lock` + full test/lint gates), reports any protected-file diff vs `origin/<base>` in the PR job summary for `.github/CODEOWNERS` human review, and downstream repos that want hard PR rejection on any protected-file edit can run `cargo reins verify --ci --base origin/<base>`.
4. **Rustflags isolation**:
   - `cargo reins` clears `RUSTFLAGS` / `CARGO_BUILD_RUSTFLAGS` / `CARGO_TARGET_*_RUSTFLAGS`, forces `CARGO_ENCODED_RUSTFLAGS=""`, and fails closed if any ancestor `.cargo/config(.toml)` contains lint-suppressing flags such as `--cap-lints`.
5. **Fail-closed supervision**:
   - Missing/failing `git`, malformed `.reins.toml` or unknown keys, invalid Rust syntax, or missing/corrupted `reins.lock` all fail verification rather than warning and continuing.

---

## 3. Known Limitations (Honest Boundaries of L0)

L0 is a strong engineering guardrail, **not** formal verification:

1. **Sampling vs. Proof**: Plain Oracle differential tests validate thousands of structured and fuzzed inputs, not *all* possible inputs. Edge cases outside tested distributions can still escape until formal proofs (Phase 2 Kani / Phase 3 Verus) are added.
2. **Library-internal panics**: Clippy lints cannot rule out every standard-library function that panics on bad arguments (e.g., `slice::split_at`, `copy_from_slice`, `Vec::remove`, `assert!` in non-`Result` functions, or OOM/stack overflow). Ruling out all panics requires bounded/deductive verification (Phase 2+).
3. **"No panic" ≠ "Correctness"**: Replacing `slice[i]` with `let Some(x) = slice.get(i) else { return; }` or using `saturating_add` eliminates panics, but can turn broken invariants into **silent output corruption** if fallback branches are reachable. Branch coverage and mutation testing (Phase 2) are needed to audit unreachable/fallback paths.
4. **`reins-contracts` under Kani**: The current declarative `requires!` macro expands to `kani::assume` inside the callee body, which can mask caller bugs under Kani if misused. Phase 2 will migrate `reins-contracts` to proc-macros targeting Kani's native `#[kani::requires]` / `#[kani::proof_for_contract]` function contracts.
5. **Third-party crates (`crates.io`)**: Workspace `[workspace.lints]` intentionally do not govern third-party dependencies. Like FFI axioms in Rattle, third-party crates are **trusted axioms**; dependency supply-chain auditing (`cargo-deny`, `cargo-vet`) is planned for Phase 4.

---

## 4. Trusted Computing Base (TCB)

To trust a green PR merge, you trust:

| Component | Role |
|---|---|
| `rustc`, `clippy`, `rustfmt`, `cargo` | Compilation, type/borrow checking, `forbid` lint enforcement, test execution |
| GitHub Branch Protection + `CODEOWNERS` + Actions Runners | Prevents bypassing CI, merging without Code Owner approval, or tampering with the runner environment |
| `cargo-reins` + its locked `Cargo.lock` dependencies (`syn`, `proc-macro2`, `toml`, `serde_json`, `sha2`) | AST audit, manifest/config guard, SHA-256 lockfile, git diff check, test inventory check |
| Human-reviewed files | `Cargo.toml`, `clippy.toml`, `.reins.toml`, `reins.lock`, `.github/workflows/ci.yml`, `.github/CODEOWNERS`, and `**/spec_*.rs` |

---

## 5. Required GitHub Repository Settings (Activation Checklist)

To activate the CI trust anchor on `main`, a repository admin must configure **Settings → Branches → Branch protection rules** (or Rulesets) for `main`:

1. **Require a pull request before merging** (no direct pushes to `main`).
2. **Require review from Code Owners** (activates `.github/CODEOWNERS`).
3. **Require status checks to pass before merging**: select `Verify (ubuntu-latest)`, `Verify (macos-latest)`, `Verify (windows-latest)`, `MSRV Check (Rust 1.88.0)`, and `Benchmarks & Red-Team Suite (Ubuntu)`.
4. **Optional stricter PR gate for downstream business repos**: replace `cargo reins verify --ci` with `cargo reins verify --ci --base origin/${{ github.base_ref }}` in CI if you want any PR touching protected specs/manifests/lockfile to fail CI outright until explicitly approved.
