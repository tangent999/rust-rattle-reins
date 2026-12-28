# reins-verus-kernel

Safe Rust library for LZ-style encoding and decoding, sorted batch searches,
indexed gather, sparse matrix operations and signed decimal output. Use
`cargo add reins-verus-kernel@0.5.0` to add it to a project. The Cargo library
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
the [source workspace](https://github.com/tangent999/rust-rattle-reins/tree/main)
and [verification guide](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/local.md).

## Decimal lines and bounded buffers

```rust
use reins_verus_kernel::{append_decimal_line, append_bounded};
let mut buf = b"id=".to_vec();
append_decimal_line(&mut buf, -42);
assert_eq!(buf, b"id=-42\n");
assert!(!append_bounded(&mut buf, b"more", 8));
assert_eq!(buf, b"id=-42\n");
```

The decimal contract covers every i64, including the minimum, and preserves
the prefix. The byte limit includes the prefix. A write exceeding the limit
returns false without changing the buffer. Neither operation guarantees
allocation success. For a reference implementation use standard decimal
formatting and a checked length sum before Vec::extend_from_slice. Compare
the whole application before switching. See tests/component_consumer.py
in the source workspace for reference, checked and verified measurements.
