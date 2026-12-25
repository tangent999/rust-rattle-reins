# From a Simple Spec to Fast, Governed Rust

> Workflow principles adapted for standard Rust/Cargo from
> `anthropics/rattle` (`skills/rattle/references/large.md`, Apache-2.0, Copyright 2026 Anthropic PBC).

Work in this order. Rewriting complex optimizations after changing the specification is the largest avoidable cost.

1. **Settle the Specification First.**
   Ask what a lazy or adversarial implementation could return and still pass your spec (e.g., silently truncating output, ignoring an error, or overflowing on a huge input). Explicitly specify error cases and resource caps (like `max_output`).

2. **Write the Plain Oracle (`spec_*.rs`).**
   Implement the specification in the simplest, shortest Safe Rust possible. Zero cleverness, zero bit-twiddling, zero caching. A human should be able to audit it in minutes.

3. **Build the Differential & Bolero Harness (`tests/spec_*.rs`, `tests/bolero_*.rs`).**
   Before writing a single line of optimization, write edge-case tests, round-trip invariants, and unified Bolero property/Kani harnesses comparing any candidate implementation against the Plain Oracle on both valid and hostile inputs. Let tests fail loudly (via `.expect()` / `assert!`, enabled by `clippy.toml` inside `#[test]`) rather than skipping assertions inside `if let Some(...)`.

4. **Decouple Heuristics from Correctness.**
   Keep search heuristics, hash tables, ordering, and scheduling completely separate from the narrow validator/emitter that commits output. If a heuristic produces a bad guess, the validator rejects it and falls back cleanly.

5. **Eliminate Bounds Checks & Silent Fallbacks via Types & Slices — Not `unsafe`.**
   Before ever considering `unsafe`, write hot loops using:
   - `as_chunks::<N>()` (Rust 1.88+) / `chunks(N)` / `split_at_checked` / iterators (LLVM auto-vectorizes these across x86-64 AVX2/AVX-512 and ARM64 NEON!).
   - Boundary validation into `NonEmptySlice` / `BoundedUsize`.
   - Bulk stdlib primitives (`extend_from_slice`, `extend_from_within`, `copy_from_slice`, `resize`).

6. **Audit Silent Fallback Branches & Prove Correctness (L1 / L2 / L3).**
   Forbidding `slice[i]` removes indexing panics, but replacing it with `let Some(x) = slice.get(i) else { return; }` or `saturating_add` can turn broken invariants into silent output corruption, and stdlib calls like `Vec::with_capacity(usize::MAX)` can still panic.
   - **L1**: Run `cargo reins coverage` (`cargo-llvm-cov`) to expose uncovered region/fallback branches and refactor them away.
   - **L2**: Annotate every `pub fn` in L2 crates with `#[reins::requires]` / `#[reins::ensures]` / `#[reins::modifies]` and write `#[kani::proof_for_contract(...)]` harnesses (`cargo reins kani`) to prove bounded panic-freedom and contract compliance.
   - **L3**: For small critical kernels (parsers, codecs, financial/protocol state machines), isolate them into an L3 Verus crate (`[package.metadata.verus] verify = true`), write mathematical `spec fn`s in `spec_*.rs`, and prove unbounded functional equivalence with `verus!` + `cargo reins verus` (`--no-cheating`)—eliminating dead fallback branches completely.

7. **Optimize in Strict Priority Order (Measure Every Step).**
   1. Algorithm & data layout (AoS -> SoA, cache locality, compact structs)
   2. Memory allocations (pre-size with bounded `Vec::with_capacity`, reuse buffers, avoid hot-path allocations)
   3. Branches (move cold error paths out of hot loops, minimize data-dependent branching)
   4. Portable chunked/SIMD operations (`as_chunks::<8>()` / `as_chunks::<16>()`)
   5. Parallelism (disjoint slice splitting via `split_at_mut` or `rayon`)
   6. Only as a last resort: isolate tiny `unsafe` kernels into a dedicated sub-crate verified with `cargo miri test` and `cargo kani`.

8. **Plant Bugs Automatically to Test Your Reins (`cargo reins mutants`).**
   Automate Rattle `large.md` Step 12 by running `cargo reins mutants` (`cargo-mutants`) on L1/L2 crates. Inspect every surviving mutant: either your tests/oracle missed an invariant, or the code contains an unnecessary fallback branch.
