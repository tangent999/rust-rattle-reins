# reins-verus-kernel

Safe Rust library for LZ-style encoding and decoding, sorted batch searches,
indexed gather, sparse matrix operations and signed decimal output. Use
`cargo add reins-verus-kernel@0.3.1` to add it to a project. The Cargo library
runs without a local Verus installation.

```rust
use reins_verus_kernel::{VerifiedSortedVec, encode_zero_check, decode_zero_check};

let data = vec![1, 2, 2, 5, 10];
let sorted = VerifiedSortedVec::new(data).expect("input sorted");
let result = sorted.batch_lower_bound_zero_check(&[2, 0, 8, 11, 5]);
assert_eq!(result, vec![1, 0, 4, 5, 3]);

let input = b"abcabcabcabc";
let encoded = encode_zero_check(input);
assert_eq!(decode_zero_check(&encoded, input.len()).as_deref(), Ok(input.as_slice()));
```

Construct the sorted vector once to validate ordering. A batch returns the
first index whose value is at least each query, or the length. Four independent
searches share each iteration on one thread. A scalar tail handles short batches.
The encoder uses a 1 KiB prefix cache in addition to its hash table. The wire
format is specific to Reins. It is not a DEFLATE or gzip stream.

The historical `zero_check` suffix does not guarantee zero runtime checks.
The published package was verified in the source workspace against its Verus
specifications, with trusted primitives from `reins-proved-ops`. Compiling
a downstream crate does not verify that crate. For proof reproduction, see
the [source workspace](https://github.com/tangent999/rust-rattle-reins/tree/v0.3.1)
and [verification guide](https://github.com/tangent999/rust-rattle-reins/blob/v0.3.1/docs/local.zh-CN.md).
