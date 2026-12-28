# reins-verus-kernel

[简体中文](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/README.zh-CN.md) · [Rust API](https://docs.rs/reins-verus-kernel/) · [Verification guide](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/local.md)

Use these Rust functions for batch search, indexed sums, sparse matrix products, LZ-style compression and decimal output. The library exposes safe Rust APIs. You can call them without installing Verus or the Reins CLI.

```sh
cargo add reins-verus-kernel
```

## Append a decimal record without rebuilding the prefix

```rust
use reins_verus_kernel::{append_bounded, append_decimal_line};

let mut line = b"id=".to_vec();
append_decimal_line(&mut line, -42);
assert_eq!(line, b"id=-42\n");

assert!(!append_bounded(&mut line, b"more", 8));
assert_eq!(line, b"id=-42\n");
```

`append_decimal_line` accepts every `i64`, including the minimum, and writes one LF. Use `append_decimal` to omit the newline. `append_bounded` counts the prefix toward the byte limit. The four extra bytes above would take the buffer from 7 to 11 bytes, so it returns `false` and leaves the buffer alone. Allocation can still fail.

## Look up several keys in one sorted vector

```rust
use reins_verus_kernel::VerifiedSortedVec;

let positions = VerifiedSortedVec::new(vec![1, 2, 2, 5, 10])
    .map(|sorted| sorted.batch_lower_bound_zero_check(&[2, 0, 8, 11, 5]));
assert_eq!(positions, Some(vec![1, 0, 4, 5, 3]));
```

The constructor returns `None` for unsorted input. Build it once and reuse it for each batch. A query returns the first index whose value is at least the key, or the vector length if no value qualifies. The two copies of `2` show why the first position matters.

The implementation interleaves four independent searches on one thread and handles the tail separately. [The numeric kernels](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/perf_kernels.rs) also include `VerifiedIndexMap` for indexed sums and `VerifiedCsrMatrix` for sparse matrix-vector products.

## Round-trip a byte string

```rust
use reins_verus_kernel::{decode_zero_check, encode_zero_check};

let input = b"abcabcabcabc";
let encoded = encode_zero_check(input);
let result = decode_zero_check(&encoded, input.len());
assert_eq!(result.as_deref(), Ok(input.as_slice()));
```

The decoder takes an output limit. The encoder uses a 1 KiB prefix cache in addition to its hash table. This codec has its own wire format. Use a compatible codec for DEFLATE or gzip data.

## What the proofs cover

Verus checks the library against the [codec](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_codec.rs), [decimal](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_decimal.rs) and [numeric](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_kernels.rs) specifications. This relies on the models and trusted implementations in `reins-proved-ops`. A downstream application needs its own integration tests.

Functions named `zero_check` can still contain runtime checks. Compare the checked and optimized paths on your inputs, including setup and reuse. The [independent consumer](https://github.com/tangent999/rust-rattle-reins/blob/main/tests/component_consumer.py) and [benchmark report](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/benchmarks.md) show how.
