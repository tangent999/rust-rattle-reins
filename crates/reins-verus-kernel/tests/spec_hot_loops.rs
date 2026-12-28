//! Wire-format vectors recorded with 0.3.0 and independent partition-point checks.
use reins_verus_kernel::{VerifiedSortedVec, decode_zero_check, encode_zero_check};

#[test]
fn four_lane_lower_bounds_keep_query_order_and_duplicate_positions() {
    let queries = [u64::MAX, 0, 3, 2, 4, 1, 9, u64::MAX, 3, 0, 2, 1, 3, 7, 8];
    for data in [
        vec![],
        vec![0],
        vec![u64::MAX],
        vec![3; 32],
        vec![1, 2, 2, 3, 3, 3, 3, u64::MAX, u64::MAX],
        (0..257).collect(),
    ] {
        let sorted = VerifiedSortedVec::new(data.clone()).expect("sorted fixture");
        for count in 0..=queries.len() {
            let batch = &queries[..count];
            let expected: Vec<_> = batch
                .iter()
                .map(|q| data.partition_point(|v| v < q))
                .collect();
            assert_eq!(sorted.batch_lower_bound_zero_check(batch), expected);
        }
    }
}

#[test]
fn prefix_cache_keeps_existing_wire_bytes_and_overlapping_matches() {
    let cases: &[(&[u8], &[u8])] = &[
        (b"abcabcabcabca", &[2, 97, 98, 99, 135, 2]),
        (b"aaaabaaaaaaa", &[0, 97, 128, 0, 0, 98, 128, 3, 129, 1]),
        (&[b'a'; 262], &[0, 97, 255, 0, 255, 128, 0, 97]),
        (
            b"abcAcdxxabcAcdxxabcAcdxx",
            &[7, 97, 98, 99, 65, 99, 100, 120, 120, 141, 7],
        ),
    ];
    for &(input, wire) in cases {
        assert_eq!(encode_zero_check(input), wire);
        assert_eq!(decode_zero_check(wire, input.len()).as_deref(), Ok(input));
    }
    for period in [1, 2, 3, 7, 8, 9, 127, 128, 129, 255, 256, 257] {
        let pattern: Vec<u8> = (0..=255).chain([0]).take(period).collect();
        for len in [0, 1, 2, 3, 4, 7, 8, 9, 127, 128, 129, 130, 131, 512, 1023] {
            let input: Vec<_> = pattern.iter().copied().cycle().take(len).collect();
            let wire = encode_zero_check(&input);
            assert_eq!(decode_zero_check(&wire, len), Ok(input));
        }
    }
}
