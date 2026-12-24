# `reins-contracts`

Zero-dependency, `#![no_std]`, cross-platform contract macros and type-level invariant newtypes for AI-governed Rust.

Part of [`rust-rattle-reins`](https://github.com/tangent999/rust-rattle-reins), conceptually inspired by Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0).

## Usage

```rust
use reins_contracts::{BoundedUsize, NonEmptySlice, compile_assert, ensures, invariant, requires};

const _: () = {
    compile_assert!(core::mem::size_of::<u32>() == 4, "u32 must be 4 bytes");
};

pub fn first_plus_one(slice: NonEmptySlice<'_, u8>) -> u8 {
    requires!(!slice.is_empty());
    let head = *slice.head();
    let out = head.saturating_add(1);
    ensures!(out >= head);
    out
}
```

- **Debug / Test builds**: `requires!`, `ensures!`, `invariant!` check with `debug_assert!`.
- **Kani builds (`#[cfg(kani)]`)**: automatically lower to `kani::assume` and `kani::assert`.
- **Release builds**: compile away to zero runtime overhead.

## License

Apache-2.0.
