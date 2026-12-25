# `reins-proved-ops`

Human-audited, Verus-specified TCB primitives that lower **Assurance Level L3** unbounded deductive proofs (`verus!`, `--no-cheating`) directly to Rattle-grade zero-bounds-check, zero-zero-fill, LLVM-`assume`-guided machine code — **without ever granting arbitrary `unsafe` to AI-generated L3 kernels**.

## Trust Model (`P3-G`)

- Protected by `reins.lock` (v3) and `.github/CODEOWNERS`.
- `cargo-reins` enforces that **only L3 Verus crates** may depend on `reins-proved-ops`, and **every executable `fn` (public or private)** inside an L3 crate depending on `reins-proved-ops` must live inside `verus! { ... }` and pass `cargo reins verus` (`--no-cheating`).
- AI-authored L3 kernels retain `unsafe_code = "forbid"` in their own `Cargo.toml`.
- **Never use with L2 Kani** (bounded proofs cannot soundly justify unchecked operations on arbitrary-length slices).
- In debug/test/Miri runs (`cfg!(debug_assertions)`), every primitive dynamically validates its precondition via `debug_assert!`. In `--release`, every primitive lowers (`#[inline(always)]`) to unchecked loads/stores, uninitialized `Vec` spare-capacity writes, hardware `cmov`, and `core::hint::assert_unchecked` / `unreachable_unchecked`.

## Primitive Summary

- **Zero-check indexing**: `slice_get_unchecked`, `slice_set_unchecked`, `array_get_unchecked`, `array_set_unchecked`
- **Single-instruction unaligned word loads**: `slice_read_u32_le_unchecked`, `slice_read_u64_le_unchecked`
- **Proof → LLVM hints & unchecked math**: `proved_assume` (`llvm.assume`), `proved_unreachable`, `proved_select_unpredictable` (hardware `cmov`), `proved_add`, `proved_sub`, `proved_usize_to_u8`, `proved_u32_to_usize`
- **Capacity-tracked zero-zero-fill buffer (`ProvedBuf<T>`)**: `with_capacity`, `ensure_spare`, `len`, `is_empty`, `as_slice`, `get_unchecked`, `push_unchecked`, `push2_unchecked`, `extend_from_subslice_unchecked`, `extend_tag_and_subslice_unchecked`, `extend_repeat_unchecked`, `extend_from_within_unchecked`, `into_vec`

## Minimal L3+ Usage Example

```rust
use reins_proved_ops::{ProvedBuf, proved_add, proved_assume, slice_get_unchecked};
use vstd::prelude::*;

verus! {
pub fn copy_doubled_zero_check(src: &[u64]) -> (out: Vec<u64>)
    ensures
        out@.len() == src@.len(),
        forall|i: int| 0 <= i < src@.len() ==> out@[i] == src@[i].wrapping_mul(2),
{
    let n = src.len();
    let mut buf: ProvedBuf<u64> = ProvedBuf::with_capacity(n);
    let mut i: usize = 0;
    while i < n
        invariant
            0 <= i <= n,
            n == src@.len(),
            buf@.len() == i,
            buf.spec_cap() >= n,
            forall|j: int| 0 <= j < i ==> buf@[j] == src@[j].wrapping_mul(2),
        decreases n - i,
    {
        let v = *slice_get_unchecked(src, i);
        buf.push_unchecked(v.wrapping_mul(2));
        i = proved_add(i, 1);
    }
    buf.into_vec()
}
} // verus!
```

See [`skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md`](https://github.com/tangent999/rust-rattle-reins/blob/main/skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md) for full L0–L3 setup templates and all L3+ zero-check optimization patterns.

## License

Apache-2.0.
