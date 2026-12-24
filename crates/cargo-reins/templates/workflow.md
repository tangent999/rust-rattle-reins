# From a Simple Spec to Fast, Governed Rust

> Workflow principles adapted for standard Rust/Cargo from
> `anthropics/rattle` (`skills/rattle/references/large.md`, Apache-2.0, Copyright 2026 Anthropic PBC).

Work in this order. Rewriting complex optimizations after changing the specification is the largest avoidable cost.

1. **Settle the Specification First.** Explicitly define error variants and resource caps (such as `max_output`).
2. **Write the Plain Oracle (`spec_*.rs`).** Implement the simplest, shortest Safe Rust possible so a human can audit it in minutes.
3. **Build the Differential Test Harness (`tests/spec_*.rs`).** Write edge-case tests, round-trip invariants, and deterministic fuzz tests comparing fast implementations against the Plain Oracle on both valid and hostile inputs.
4. **Decouple Heuristics from Correctness.** Keep search heuristics, hash tables, and scheduling separate from a narrow validator/emitter that verifies proposals before committing output.
5. **Eliminate Bounds Checks via Types & Slices — Not `unsafe`.** Use `chunks_exact(N)`, `split_at_checked`, iterators, bulk stdlib primitives (`extend_from_slice`, `extend_from_within`, `resize`), and boundary newtypes.
6. **Optimize in Priority Order (Measure Every Step):**
   1. Algorithm & data layout (AoS -> SoA, cache locality)
   2. Memory allocations (pre-size with `Vec::with_capacity`, reuse buffers)
   3. Branches (keep cold error paths out of hot loops)
   4. Portable chunked/SIMD operations (`chunks_exact(8)` / `chunks_exact(16)`)
   5. Parallelism (disjoint slice splitting via `split_at_mut` or `rayon`)
   6. Only as a last resort: isolate tiny `unsafe` kernels into a dedicated sub-crate verified with `cargo miri test` and `cargo kani`.
7. **Plant a Bug to Test Your Reins.** Deliberately introduce an off-by-one bug and confirm your tests or contracts catch it immediately, then revert.
