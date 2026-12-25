# L0–L3 Assurance Setup & L3+ Zero-Check Speedup Guide (AI Agent Reference)

This reference tells AI coding agents and maintainers **how to use `rust-rattle-reins`**, **how to configure and pass every assurance level (L0–L3)**, and **how to reach Rattle-grade zero-bounds-check performance (L3+)** while keeping `unsafe_code = "forbid"` in application/kernel code.

> **Human vs. AI Boundary**: An AI agent may suggest edits to `.reins.toml`, `Cargo.toml`, `spec_*.rs`, `.github/`, or `reins-proved-ops` when the human explicitly asks to configure or upgrade a crate's tier, **but MUST NEVER modify protected files or run `cargo reins lock` / `--allow-spec-edit` on its own** to make a failing check pass.

---

## 1. Installing & Bootstrapping `rust-rattle-reins`

### 1.1 Install the CLI Supervisor (`cargo-reins`)

Requires Rust **1.88+** with `clippy` and `rustfmt`. Works natively on Windows, macOS, and Linux (`x86-64` and `ARM64`).

```sh
# Install from GitHub (or crates.io once published)
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins

# Bootstrap an existing single-crate or Cargo workspace repository
cd your-rust-project
cargo reins init      # Appends forbid lints, creates clippy.toml, .reins.toml, AGENTS.md, CLAUDE.md, and skills/
cargo reins lock      # Human-owned: creates reins.lock v3 (SHA-256 + [tests] + [kani] + [verus])
cargo reins verify    # Runs all 6 L0 gates + static L2/L3 coverage gates
```

### 1.2 Adding Companion Crates to Your Workspace

Choose only the crates required by each member's target tier:

```toml
# L1 / L2 crates (function contracts, invariant!, compile_assert!, NonEmptySlice, BoundedUsize)
[dependencies]
reins-contracts = { git = "https://github.com/tangent999/rust-rattle-reins", package = "reins-contracts" }

# L3 Verus kernel crates (unbounded deductive proofs)
[dependencies]
vstd = "0.0.0-2026-12-20-0236"   # Must match your pinned Verus release

# L3+ Zero-Check kernel crates (ONLY permitted in L3 crates; enforced by P3-G!)
[dependencies]
reins-proved-ops = { git = "https://github.com/tangent999/rust-rattle-reins", package = "reins-proved-ops" }
vstd = "0.0.0-2026-12-20-0236"
```

### 1.3 Command Reference

| Command | Tier | Runs On | What It Checks |
|---|---|---|---|
| `cargo reins verify` | L0 + static L2/L3 | Windows / macOS / Linux | AST audit, manifest/rustflags guard, `reins.lock` + git tamper check, L2/L3 static coverage, `fmt`, `clippy -D warnings`, tests (`--include-ignored`), doc-tests, `[tests]`/`[kani]`/`[verus]` inventory |
| `cargo reins verify --ci --base origin/main` | CI Trust Anchor | CI runners | Rejects `--allow-spec-edit`; also fails if protected files or `reins.lock` differ from `origin/main` |
| `cargo reins audit` | L0 + static L2/L3 | All OSes | Fast static checks only (no compile/test) |
| `cargo reins coverage` | L1 | Linux / macOS / Windows MSVC | `cargo-llvm-cov` governed `src/` line & region coverage vs `[l1]` thresholds |
| `cargo reins mutants [--in-diff <file>]` | L1 | All OSes | `cargo-mutants` kill-score vs `[l1].min_mutation_score` (skips L3 `verus!` blocks) |
| `cargo reins kani` | L2 | Linux / macOS / WSL2 | `cargo kani -Z function-contracts -Z stubbing --tests` |
| `cargo reins verus` | L3 / L3+ | Windows / macOS / Linux | `cargo verus verify --package <L3> --fwd-verus-args-to roots -- --no-cheating` |
| `cargo reins verify --miri` | UB Check | Nightly + `miri` | Executes tests under Miri (including `reins-proved-ops` `debug_assert!` + pointer safety) |
| `cargo reins lock` | Human-Only | All OSes | Regenerates `reins.lock` v3 after human-approved spec/manifest/test changes |

---

## 2. Configuring Tiered Assurance Levels (`L0`–`L3`)

Declare per-crate levels in `.reins.toml` (unlisted workspace crates default to `L0`):

```toml
protected_file_prefix = "spec_"
# Optional: enforce git diff against a base branch automatically
# base_branch = "origin/main"

[levels]
my-cli-crate = "L0"          # Glue/CLI: fast compile-time guardrails only
my-parser = "L1"             # Plain Oracle + Bolero + coverage + mutation gates
my-protocol = "L2"           # L1 + Kani function contracts on 100% of pub fns
my-crypto-kernel = "L3"      # L1 + Verus unbounded deductive proofs (+ optional L3+ zero-check)

[l1]
min_line_coverage = 85.0     # Exposes untested / dead silent-fallback branches
min_region_coverage = 80.0
min_mutation_score = 80.0    # Automates Rattle bug-planting oracle strength check
mutants_exclude_spec = true

[l2]
require_pub_fn_contracts = true
min_contract_coverage = 100.0

[l3]
require_pub_fn_specs = true
min_verified_coverage = 100.0
forbid_trusted_in_non_spec = true
check_api_safety = true              # Forbids unchecked `requires` on `pub fn`
allow_proved_indexing_arithmetic = true  # Relaxes ONLY indexing_slicing + arithmetic_side_effects in L3
allow_proved_unsafe = false          # Keep `unsafe_code = "forbid"`! Use `reins-proved-ops` instead.
also_require_kani = false            # Set true only if an L3 crate must ALSO run Kani
```

### 2.1 Level L0 — Hardened Compile-Time Guardrail (Default for All Crates)

**Setup Checklist**:
1. Root `Cargo.toml` defines all 30 mandatory `forbid` lints (`[workspace.lints]` or `[lints]`).
2. Every L0/L1/L2 workspace member `Cargo.toml` MUST inherit strictly with zero local overrides:
   ```toml
   [lints]
   workspace = true
   ```
3. Keep `clippy.toml` at workspace root (`allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`, `allow-panic-in-tests = true`, `allow-indexing-slicing-in-tests = true`, and `disallowed-methods = [{ path = "std::process::abort", ... }]`).
4. Never put `--cap-lints` or `-A` in `.cargo/config.toml` or `RUSTFLAGS`.

**What L0 Blocks Automatically**:
- `#[allow]`, `#[expect]`, `#[ignore]`, nested `cfg_attr`, dead `#[cfg(any())]`/`#[cfg(false)]`, off-matrix/unpaired platform `#[cfg(target_os = ...)]` inside `#[test]`, `#[path = "../..."]`, `include!("../...")`, `todo!`/`unimplemented!`/`dbg!`, `unsafe`, `.unwrap()`/`.expect()`/`panic!`/`unreachable!`, `slice[i]`, unchecked `a + b`, lossy `as` casts, `let _ = fallible()`, and tampering with `spec_*.rs` or `reins.lock`.

### 2.2 Level L1 — Differential, Coverage & Mutation Tested

**When to Use**: Core business logic, parsers, serializers, state machines where you want strong automated oracle validation without formal-proof overhead.

**Setup Checklist**:
1. Set `my-crate = "L1"` in `.reins.toml` `[levels]`.
2. Write a minimal, human-auditable **Plain Oracle** in `src/spec_<topic>.rs` (automatically SHA-256 locked by `reins.lock` because of `protected_file_prefix = "spec_"`).
3. Write differential + hostile-input tests in `tests/spec_<topic>.rs` and unified `bolero` property tests in `tests/bolero_*.rs`.
4. Install and run L1 tools:
   ```sh
   rustup component add llvm-tools-preview
   cargo install --locked cargo-llvm-cov cargo-mutants
   cargo reins coverage
   cargo reins mutants
   ```
5. **Fixing L1 Failures**:
   - Low region coverage usually means dead `else { return; }` fallback branches added to appease `indexing_slicing = "forbid"`. Refactor with `as_chunks::<N>()`, `chunks()`, `NonEmptySlice`, or `BoundedUsize` to remove impossible branches.
   - Surviving mutants mean your tests/oracle missed a boundary invariant — strengthen `tests/spec_*.rs` (with human sign-off) or simplify redundant logic.

### 2.3 Level L2 — Bounded Formal Verification via Kani Function Contracts

**When to Use**: Parsers, wire framers, codecs, protocol builders where you want **bounded exhaustive proof** of panic-freedom (including stdlib panics like `Vec::with_capacity(usize::MAX)`, `split_at`, overflow, OOB) and contract compliance.

**Setup Checklist**:
1. Set `my-crate = "L2"` in `.reins.toml` `[levels]` and depend on `reins-contracts`.
2. Annotate **every** non-`spec_*` `pub fn` (free functions and inherent `impl` methods) with `#[reins::requires(...)]`, `#[reins::ensures(|ret| ...)]` (supporting `old(...)`), and `#[reins::modifies(...)]` when mutating via `&mut`:
   ```rust
   use reins_contracts::{NonEmptySlice, invariant, reins};

   #[reins::requires(limit > 0)]
   #[reins::ensures(|ret| *ret <= input.len() && *ret <= limit)]
   pub fn bounded_prefix_len(input: &[u8], limit: usize) -> usize {
       let mut n: usize = 0;
       for &b in input {
           if b == 0 || n >= limit {
               break;
           }
           n = n.saturating_add(1);
           invariant!(n <= limit);
       }
       n
   }

   #[cfg(kani)]
   mod kani_proofs {
       use super::*;

       #[kani::proof_for_contract(bounded_prefix_len)]
       #[kani::unwind(9)]
       fn verify_bounded_prefix_len() {
           let buf: [u8; 8] = kani::any();
           let limit: usize = kani::any();
           kani::assume(limit > 0 && limit <= 8);
           let _: usize = bounded_prefix_len(&buf, limit);
       }
   }
   ```
3. Use `#[kani::stub_verified(callee)]` in caller harnesses to verify modularly without re-unrolling callee loops.
4. **Hard L2 Anti-Cheating Rules (`P2-A`..`P2-E`)**:
   - NEVER put `#[cfg(kani)]` or `kani::assume(...)` inside governed `src/` function bodies (only inside `#[cfg(kani)] mod`, `#[kani::proof*]` harnesses, or `tests/`).
   - NEVER use `kani::assume(false)` or `#[kani::should_panic]`.
   - NEVER wrap production code in `#[cfg(not(test))]` / `#[cfg(not(kani))]`.
   - NEVER delete a locked harness from `reins.lock` `[kani]`.
   - **Important Soundness Boundary**: Kani is **bounded** (`#[kani::unwind(N)]`). NEVER use L2 Kani proofs to justify `unsafe` or `get_unchecked` on variable-length slices!
5. Run locally (Linux/macOS/WSL2) and in CI:
   ```sh
   cargo install --locked kani-verifier && cargo kani setup
   cargo reins kani
   ```

### 2.4 Level L3 — Unbounded Deductive Proofs via Verus

**When to Use**: Small critical kernels (hundreds to a few thousand lines: codecs, cryptographic/hashing cores, packet parsers, sparse/index math, ledger/consensus transitions) where you want **unbounded mathematical proof for ALL input lengths**.

**Setup Checklist**:
1. Isolate the kernel into its own Cargo crate (e.g., `crates/my-verus-kernel`) and set `my-verus-kernel = "L3"` in `.reins.toml` `[levels]`.
2. In the L3 crate's `Cargo.toml`, add `[package.metadata.verus] verify = true`, depend on `vstd`, and (if `[l3].allow_proved_indexing_arithmetic = true`) keep **all 28 non-relaxed `forbid` lints** including `unsafe_code = "forbid"`, omitting only `indexing_slicing` and `arithmetic_side_effects`:
   ```toml
   [package.metadata.verus]
   verify = true

   [dependencies]
   vstd = "0.0.0-2026-12-20-0236"
   # Optional for L3+ zero-check speed:
   reins-proved-ops = { git = "https://github.com/tangent999/rust-rattle-reins", package = "reins-proved-ops" }

   [lints.rust]
   unsafe_code = "forbid"
   unused_must_use = "forbid"
   # ... plus all 26 non-relaxed Clippy forbid lints (see crates/reins-verus-kernel/Cargo.toml)
   ```
3. Put pure mathematical specifications (`pub open spec fn`) in a protected `src/spec_<name>.rs` file inside `verus! { ... }`.
4. Put every implementation function (`exec fn`) and helper lemma (`proof fn`) inside `verus! { ... }` with explicit `ensures` (or `returns`), `invariant`, and `decreases`.
5. **Public API Safety (`check_api_safety = true`)**:
   - **NEVER put `requires` on a `pub fn`** in an L3 crate (unverified Rust callers would not have to check it).
   - Instead, validate inputs dynamically and return `Option`/`Result`, OR validate once in `pub fn new(...) -> Option<Self>` and lock the invariant inside a **private-field struct with `#[verifier::type_invariant]`** (then unlock it inside methods with `proof { use_type_invariant(self); }`).
6. **Hard L3 Anti-Cheating Rules (`P3-A`..`P3-G`)**:
   - NEVER use `assume(...)`, `admit()`, `admit::<()>()`, `axiom fn`, `assume_specification`, `#[verifier::external*]`, `#[verifier::assume_*]`, `#[verifier::exec_allows_no_decreases_clause]`, or `#[verus::trusted]`/`#[trusted]` in governed non-spec `src/`.
   - Restrict `#[cfg(verus_only)]` strictly to ghost `use` imports (never branch executable code on `verus_only` or `verus_keep_ghost*`).
   - NEVER define a `pub fn` or `impl Trait for Struct` outside `verus! { ... }`, and NEVER alias `use ...::verus as ...`.
   - When depending on `reins-proved-ops`, **NO executable `fn` (public OR private)** may exist outside `verus! { ... }` in non-spec `src/` (`P3-G`).
7. Verify with Verus (prebuilt binaries for Windows/macOS/Linux from `verus-lang/verus/releases`, placed on `PATH` or `CARGO_VERUS` or `target/tools/verus/verus-*/`):
   ```sh
   cargo reins verus   # Always invokes `cargo verus verify -- --no-cheating`
   ```

---

## 3. L3+ Zero-Check Execution: Squeezing Rattle-Level Speed

### 3.1 Why Standard L3 Verus Still Leaves Performance on the Table

Verus erases all `spec`/`proof`/`invariant` annotations before `rustc` + LLVM generates machine code. Consequently:
- Standard `slice[i]` inside `verus!` still emits runtime `panic_bounds_check` whenever LLVM cannot independently prove `i < len` (especially **data-dependent indirect indices** like `table[indices[i]]`, `x[col_idx[k]]`, `head[slot]`, or binary-search `data[mid]`).
- Safe `Vec::resize(target_len, 0u8)` followed by `copy_within` writes memory **twice** (zero-fill + overwrite).
- Short-length `copy_nonoverlapping`/`write_bytes` (`<= 32B`) inside tight parser/codec loops can emit external `memcpy`/`memset` calls that spill caller-saved registers.

### 3.2 How `reins-proved-ops` Bridges Z3 Proofs Directly to LLVM

`reins-proved-ops` is a tiny, human-audited TCB crate protected by `reins.lock` + `CODEOWNERS`. **Your L3 kernel crate keeps `unsafe_code = "forbid"`**, yet calls `reins_proved_ops::*` inside `verus! { ... }`:
- Under `cargo reins verus` (`--no-cheating`), Z3 **mathematically proves** every primitive's `requires` precondition for all unbounded inputs.
- Under `cargo test` / `cargo miri test`, every primitive checks its precondition dynamically with `debug_assert!`.
- Under `--release`, every primitive inlines (`#[inline(always)]`) directly to unchecked loads/stores, `llvm.assume`, hardware `cmov`, and uninitialized `ProvedBuf<T>` spare-capacity writes — achieving **0 `panic_bounds_check` instructions in hot loops**.

### 3.3 Complete `reins-proved-ops` API Quick Reference

| Primitive | Verus `requires` (Proved by Z3) | Verus `ensures` | `--release` Lowering |
|---|---|---|---|
| `slice_get_unchecked(s, i)` | `i < s@.len()` | `*r == s@[i]` | `s.get_unchecked(i)` (0 bounds checks) |
| `slice_set_unchecked(s, i, v)` | `i < old(s)@.len()` | `final(s)@ == old(s)@.update(i, v)` | `*s.get_unchecked_mut(i) = v` |
| `array_get_unchecked(ar, i)` | `i < N` | `*r == ar@[i]` | `ar.get_unchecked(i)` |
| `array_set_unchecked(ar, i, v)` | `i < N` | `final(ar)@ == old(ar)@.update(i, v)` | `*ar.get_unchecked_mut(i) = v` |
| `slice_read_u32_le_unchecked(s, off)` | `off + 4 <= s@.len()` | `val == spec_u32_from_le_bytes(...)` | 1-insn unaligned 32-bit `mov` |
| `slice_read_u64_le_unchecked(s, off)` | `off + 8 <= s@.len()` | `val == spec_u64_from_le_bytes(...)` | 1-insn unaligned 64-bit `mov` |
| `proved_assume(cond)` | `cond` (MUST be proved!) | — | `core::hint::assert_unchecked(cond)` (`llvm.assume`) |
| `proved_unreachable::<T>()` | `false` (logical contradiction) | — | `core::hint::unreachable_unchecked()` |
| `proved_select_unpredictable(c, t, f)` | *(none)* | `r == if c { t } else { f }` | `core::hint::select_unpredictable` (hardware `cmov`) |
| `proved_add(a, b)` / `proved_sub(a, b)` | `a + b <= usize::MAX` / `b <= a` | `r == a + b` / `r == a - b` | `unchecked_add` / `unchecked_sub` (`nuw`) |
| `proved_usize_to_u8(v)` | `v <= 255` | `b as nat == v as nat` | Low-byte move (0 `try_from` branch) |
| `proved_u32_to_usize(v)` | `v <= usize::MAX` | `r as nat == v as nat` | Zero-extend (0 branch on 32/64-bit) |
| `ProvedBuf::<T>::with_capacity(cap)` | *(none)* | `b@ == empty`, `b.spec_cap() >= cap` | `Vec::with_capacity(cap)` |
| `ProvedBuf::<T>::ensure_spare(add)` | `len + add <= usize::MAX` | `spec_cap() >= len + add` | Single compare + `#[cold]` reserve |
| `ProvedBuf::<T>::push_unchecked(v)` | `len < spec_cap()` | `final@ == old@.push(v)` | Raw pointer write + `set_len` (0 cap check) |
| `ProvedBuf::<u8>::push2_unchecked(a, b)` | `len + 2 <= spec_cap()` | `final@ =~= old@ + seq![a, b]` | 2 raw stores + single `set_len` |
| `ProvedBuf::<u8>::extend_from_subslice_unchecked(src, st, n)` | `st + n <= src@.len()`, `len + n <= spec_cap()` | `final@ =~= old@ + src@[st..st+n]` | Inline `u64` copy (`<=32B`) / `memcpy` into uninit spare |
| `ProvedBuf::<u8>::extend_tag_and_subslice_unchecked(tag, src, st, n)` | `st + n <= src@.len()`, `len + 1 + n <= spec_cap()` | `final@ =~= old@ + seq![tag] + src@[st..st+n]` | Single tag write + inline copy into uninit spare |
| `ProvedBuf::<u8>::extend_repeat_unchecked(byte, n)` | `len + n <= spec_cap()` | `final@ =~= old@ + repeat(byte, n)` | Inline `u64` broadcast (`<=32B`) / `memset` into uninit spare |
| `ProvedBuf::<u8>::extend_from_within_unchecked(st, n)` | `st + n <= old@.len()`, `old@.len() + n <= spec_cap()` | `final@ =~= old@ + old@[st..st+n]` | Disjoint `copy_nonoverlapping` into uninit spare (**0 `resize(0)`**) |

### 3.4 Four Proven L3+ Zero-Check Design Patterns

#### Pattern 1: Validate Once via `#[verifier::type_invariant]` → Zero-Check Indirect Loops
Ideal for indirect gather, CSR sparse matrices, graphs, bytecode jump tables, and dictionary-encoded columns (+15%–39% over checked L3, 1.3×–1.8× over L0 Safe):

```rust
use reins_proved_ops::{proved_add, proved_assume, slice_get_unchecked};
use vstd::prelude::*;

verus! {
pub struct VerifiedIndexMap {
    indices: Vec<usize>,
    bound: usize,
}

impl VerifiedIndexMap {
    #[verifier::type_invariant]
    spec fn wf(self) -> bool {
        forall|i: int| 0 <= i < self.indices@.len() ==> self.indices@[i] < self.bound
    }

    pub fn new(indices: Vec<usize>, bound: usize) -> (res: Option<Self>)
        ensures true,
    {
        let mut i: usize = 0;
        while i < indices.len()
            invariant
                0 <= i <= indices@.len(),
                forall|j: int| 0 <= j < i ==> indices@[j] < bound,
            decreases indices@.len() - i,
        {
            if indices[i] >= bound { return None; }
            i += 1;
        }
        Some(VerifiedIndexMap { indices, bound })
    }

    pub fn gather_sum_zero_check(&self, table: &[u64]) -> (res: Option<u64>)
        ensures res.is_some() <==> table@.len() >= self.bound,
    {
        proof { use_type_invariant(self); }
        if table.len() < self.bound { return None; }
        proved_assume(table.len() >= self.bound); // Feeds invariant to LLVM
        let indices = self.indices.as_slice();
        let mut acc: u64 = 0;
        let mut i: usize = 0;
        while i < indices.len()
            invariant
                0 <= i <= indices@.len(),
                table@.len() >= self.bound,
                forall|j: int| 0 <= j < indices@.len() ==> indices@[j] < self.bound,
            decreases indices@.len() - i,
        {
            let idx = *slice_get_unchecked(indices, i);
            acc = acc.wrapping_add(*slice_get_unchecked(table, idx)); // 0 bounds checks; LLVM auto-unrolls 4x!
            i = proved_add(i, 1);
        }
        Some(acc)
    }
}
} // verus!
```

#### Pattern 2: Tight Proved Capacity Bound + `ProvedBuf<T>` (Zero Capacity Checks & Zero `resize(0)`)
- **Fixed/upper-bounded outputs** (e.g., CSR `SpMV` with `num_rows` outputs, batch binary search with `queries.len()` outputs, or LZ encoder with proved tight upper bound `input.len() + input.len() / 128 + 1`):
  Allocate `ProvedBuf::with_capacity(cap)` once and prove `out@.len() + k <= out.spec_cap()` in your loop invariant, then use `push_unchecked` / `push2_unchecked` / `extend_tag_and_subslice_unchecked` — **zero reallocations and zero capacity checks** for the entire pass.
- **Dynamic outputs** (e.g., LZ decoder):
  Call `out.ensure_spare(match_len)` once per token (or once before an `O(log(match_len))` doubling loop), then write directly into uninitialized spare capacity via `extend_from_subslice_unchecked` / `extend_repeat_unchecked` / `extend_from_within_unchecked` — eliminating `Vec::resize(target_len, 0)` zero-fill double-writes completely.

#### Pattern 3: Unaligned Word Loads for Hashing & Fast Comparison
Replace 3–8 byte slice constructions (`slice_subrange` + `[s[0], ..., s[7]]`) with `slice_read_u32_le_unchecked(buf, off)` and `slice_read_u64_le_unchecked(buf, off)` (1-instruction unaligned `mov` on x86-64/ARM64; prove `off + 4 <= buf@.len()` or `off + 8 <= buf@.len()` in Verus).

#### Pattern 4: Branchless `cmov` + Zero-Check for Unpredictable Searches
In binary search / selection / partitioning, combine `proved_select_unpredictable(val < target, mid, base)` with `slice_get_unchecked(data, mid)` and `ProvedBuf::push_unchecked` — eliminating both CPU branch mispredictions (~6×) and remaining bounds/capacity checks (+16%–18% on top, ~7×–8× over L0 Safe).

### 3.5 Always Verify Both Proofs AND Assembly / Multi-Round Speed

```sh
# 1. Prove unbounded correctness with zero holes
cargo reins verus

# 2. Verify zero UB dynamically (checks debug_assert! + pointer provenance in reins-proved-ops)
cargo +nightly miri test --package reins-proved-ops
cargo +nightly miri test --package my-verus-kernel

# 3. Inspect Release assembly to confirm 0 `panic_bounds_check` calls in your hot functions
cargo rustc --release --package my-verus-kernel --lib -- -C codegen-units=1 --emit=asm

# 4. Run multi-round median benchmarks (never trust a single un-warmed timing!)
cargo run --release --package reins-metrics --bin throughput_bench
```

---

## 4. CI Trust-Anchor Setup (GitHub Actions + `CODEOWNERS`)

Local `cargo reins verify` gives fast iteration; **protected CI + `CODEOWNERS` + `reins.lock`** is the actual enforcement anchor.

1. Add `.github/CODEOWNERS` protecting:
   `/Cargo.toml`, `/Cargo.lock`, `/clippy.toml`, `/mutants.toml`, `/.reins.toml`, `/reins.lock`, `/rust-toolchain.toml`, `/.cargo/`, `/.github/`, `/**/Cargo.toml`, `/**/build.rs`, `/**/spec_*.rs`, and any local TCB/governance crates (`/crates/reins-proved-ops/`, `/crates/reins-contracts/`, `/crates/cargo-reins/`).
2. Enable GitHub Branch Protection on `main` requiring PRs, Code Owner review, and required status checks for:
   - `cargo reins verify --ci` (Linux / macOS / Windows)
   - `cargo reins coverage` & `cargo reins mutants` (if L1+ crates exist)
   - `cargo reins kani` (if L2 crates exist)
   - `cargo reins verus` (MANDATORY for any L3 / L3+ crate, especially if depending on `reins-proved-ops`!)
   - `cargo +nightly miri test` (recommended whenever `reins-proved-ops` is used)
