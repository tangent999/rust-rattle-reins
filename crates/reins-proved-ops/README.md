# `reins-proved-ops`

Human-audited, Verus-specified TCB primitives that lower **Assurance Level L3** unbounded deductive proofs (`verus!`, `--no-cheating`) directly to zero-bounds-check, zero-zero-fill, LLVM-`assume`-guided machine code — **without ever granting arbitrary `unsafe` to AI-generated L3 kernels**.

## Trust Model (`P3-G`)

- Protected by `reins.lock` (v3) and `.github/CODEOWNERS`.
- `cargo-reins` enforces that **only L3 Verus crates** may depend on `reins-proved-ops`, and every call site inside an L3 crate must live inside `verus! { ... }` verified by `cargo reins verus` (`--no-cheating`).
- AI-authored L3 kernels retain `unsafe_code = "forbid"` in their own `Cargo.toml`.
- In debug/test/Miri runs, every primitive checks its precondition with `debug_assert!`. In `--release`, every primitive lowers via `#[inline(always)]` to unchecked loads/stores, uninitialized `Vec` spare-capacity writes, and `core::hint::assert_unchecked` / `unreachable_unchecked`.
