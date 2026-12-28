# `reins-contracts`

Cross-platform `#![no_std]` function contract attributes (`#[reins::requires]`, `#[reins::ensures]`, `#[reins::modifies]`), loop invariants (`invariant!`), compile-time assertions (`compile_assert!`), and type-level invariant newtypes (`NonEmptySlice`, `BoundedUsize`) for AI-governed Rust and Kani.

Part of [`rust-rattle-reins`](https://github.com/tangent999/rust-rattle-reins), conceptually inspired by Anthropic's [Rattle](https://github.com/anthropics/rattle) (Apache-2.0).

## Cargo installation

Run `cargo add reins-contracts@0.4.0` in the target package. The default
features include the attribute macros. For the separate supervision CLI use
`cargo install cargo-reins --version 0.4.0 --locked`.

## Usage

```rust
use reins_contracts::{BoundedUsize, NonEmptySlice, compile_assert, invariant, reins};

const _: () = {
    compile_assert!(core::mem::size_of::<u32>() == 4, "u32 must be 4 bytes");
};

#[reins::requires(idx < buf.len())]
#[reins::ensures(|ret| *ret <= buf.len())]
pub fn clamped_prefix(buf: &[u8], idx: usize) -> usize {
    invariant!(idx < buf.len());
    idx
}
```

- **Kani builds (`#[cfg(kani)]` with `cargo kani -Z function-contracts`)**: expands directly to Kani's native `#[kani::requires]`, `#[kani::ensures]` (with `old(...)`), and `#[kani::modifies]` function contracts—verified at call sites and modularly via `#[kani::proof_for_contract]` and `#[kani::stub_verified]`.
- **Debug / Test builds**: checks preconditions at function entry and postconditions across every return path (including early `return`, `?`, and `old(...)` snapshots) via `debug_assert!`.
- **Release builds**: zero runtime overhead; original function body compiles verbatim.
- **Deprecated statement macros**: `requires!` and `ensures!` remain available as `#[deprecated]` for 0.1.x compatibility; under `#[cfg(kani)]`, `requires!` now expands to `kani::assert` instead of `kani::assume` to prevent vacuous proofs.

## License

Apache-2.0.
