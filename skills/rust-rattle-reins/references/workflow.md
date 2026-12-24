# From a Simple Spec to Fast, Governed Rust

> Workflow principles adapted for standard Rust/Cargo from
> `anthropics/rattle` (`skills/rattle/references/large.md`, Apache-2.0, Copyright 2026 Anthropic PBC).

Work in this order. Rewriting complex optimizations after changing the specification is the largest avoidable cost.

1. **Settle the Specification First.**
   Ask what a lazy or adversarial implementation could return and still pass your spec (e.g., silently truncating output, ignoring an error, or overflowing on a huge input). Explicitly specify error cases and resource caps (like `max_output`).

2. **Write the Plain Oracle (`spec_*.rs`).**
   Implement the specification in the simplest, shortest Safe Rust possible. Zero cleverness, zero bit-twiddling, zero caching. A human should be able to audit it in minutes.

3. **Build the Differential Test Harness (`tests/spec_*.rs`).**
   Before writing a single line of optimization, write edge-case tests, round-trip invariants, and a deterministic property/fuzz test comparing any candidate implementation against the Plain Oracle on both valid and hostile inputs.

4. **Decouple Heuristics from Correctness.**
   Keep search heuristics, hash tables, ordering, and scheduling completely separate from the narrow validator/emitter that commits output. If a heuristic produces a bad guess, the validator rejects it and falls back cleanly.

5. **Eliminate Bounds Checks via Types & Slices — Not `unsafe`.**
   Before ever considering `unsafe`, write hot loops using:
   - `chunks_exact(N)` / `split_at_checked` / iterators (LLVM auto-vectorizes these across x86-64 AVX2/AVX-512 and ARM64 NEON!).
   - Boundary validation into `NonEmptySlice` / `BoundedUsize` / slice rebinding (`let buf = &buf[..n];`).
   - Bulk stdlib primitives (`extend_from_slice`, `extend_from_within`, `copy_from_slice`, `resize`).

6. **Optimize in Strict Priority Order (Measure Every Step).**
   1. Algorithm & data layout (AoS -> SoA, cache locality, compact structs)
   2. Memory allocations (pre-size with `Vec::with_capacity`, reuse buffers, avoid hot-path allocations)
   3. Branches (move cold error paths out of hot loops, minimize data-dependent branching)
   4. Portable SIMD / chunked word operations (`chunks_exact(8)` / `chunks_exact(16)`, portable SIMD crates)
   5. Parallelism (disjoint slice splitting via `split_at_mut` or `rayon`)
   6. Only as a last resort: isolate tiny `unsafe` kernels into a dedicated sub-crate verified with `cargo miri test` and (where supported) `cargo kani`.

7. **Plant a Bug to Test Your Reins.**
   After everything passes `cargo reins verify`, deliberately introduce an off-by-one bug or corrupted branch in your fast implementation and confirm that your spec tests or contracts catch it immediately. Revert the planted bug and re-verify.
