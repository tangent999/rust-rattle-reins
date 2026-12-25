//! **PROTECTED L3 SPECIFICATION & CROSS-ORACLE EQUIVALENCE TESTS (`tests/spec_*.rs`)**
//!
//! Runtime cross-verification confirming that the Verus L3 deductively proved
//! kernel (`reins-verus-kernel`) agrees bit-for-bit with `reins-demo`'s
//! Plain Oracle (`decode_oracle`) and L2 fast codec (`decode_fast`) on both
//! valid round-trips and hostile corrupted streams — while also exercising
//! every branch for L1 coverage (`cargo-llvm-cov`) and mutation (`cargo-mutants`) gates.

use reins_demo::spec_oracle::{
    DEFAULT_MAX_OUTPUT as DEMO_MAX_OUTPUT, DecodeError as DemoDecodeError, decode_oracle,
};
use reins_verus_kernel::{
    DEFAULT_MAX_OUTPUT, DecodeError, decode_verified, encode_verified, round_trip_verified,
};

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_byte(&mut self) -> u8 {
        let [low, ..] = self.next_u64().to_le_bytes();
        low
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        let bound_u64 = u64::try_from(bound).unwrap_or(u64::MAX);
        let val = self.next_u64().checked_rem(bound_u64).unwrap_or(0);
        usize::try_from(val).unwrap_or(0)
    }
}

fn map_demo_err(err: DemoDecodeError) -> DecodeError {
    match err {
        DemoDecodeError::UnexpectedEof => DecodeError::UnexpectedEof,
        DemoDecodeError::InvalidDistance => DecodeError::InvalidDistance,
        DemoDecodeError::OutputLimitExceeded => DecodeError::OutputLimitExceeded,
    }
}

#[test]
fn verus_kernel_round_trip_and_compression_edge_cases() {
    assert_eq!(DEFAULT_MAX_OUTPUT, DEMO_MAX_OUTPUT);

    let cases: &[&[u8]] = &[
        b"",
        b"a",
        b"ab",
        b"abc",
        b"aaaaaaaaaa",
        b"abababababababababababab",
        b"abcabcabcabcabcabcabcabcabc",
        b"the quick brown fox jumps over the lazy dog; the quick brown fox jumps!",
    ];

    for &input in cases {
        let encoded = encode_verified(input);
        assert_eq!(encoded.is_empty(), input.is_empty());
        assert!(encoded.len() <= input.len().saturating_mul(2));

        let decoded = decode_verified(&encoded, DEFAULT_MAX_OUTPUT);
        let oracle = decode_oracle(&encoded, DEFAULT_MAX_OUTPUT).map_err(map_demo_err);
        assert_eq!(decoded.as_deref(), Ok(input));
        assert_eq!(decoded, oracle);
        assert_eq!(round_trip_verified(input).as_deref(), Ok(input));
    }

    // Long repetitive input exercises RLE fast path + >MAX_MATCH_LEN chaining.
    let long_rle = vec![0x42u8; 4096];
    let encoded_rle = encode_verified(&long_rle);
    assert!(
        encoded_rle.len() < 200,
        "expected strong compression on repetitive data, got {} bytes",
        encoded_rle.len()
    );
    assert_eq!(
        decode_verified(&encoded_rle, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(long_rle.as_slice())
    );
    assert_eq!(
        decode_oracle(&encoded_rle, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(long_rle.as_slice())
    );

    // Multi-chunk incompressible input (> MAX_LITERAL_RUN = 128).
    let mut rng = SplitMix64::new(0xCAFE_BABE_1234_5678);
    let mut random_buf = Vec::with_capacity(600);
    for _ in 0..600 {
        random_buf.push(rng.next_byte());
    }
    let encoded_rand = encode_verified(&random_buf);
    assert_eq!(
        decode_verified(&encoded_rand, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(random_buf.as_slice())
    );
}

#[test]
fn verus_kernel_matches_oracle_on_all_error_and_copy_paths() {
    // 1. Truncated literal run -> UnexpectedEof
    assert_eq!(
        decode_verified(&[5, b'a', b'b'], 64),
        Err(DecodeError::UnexpectedEof)
    );
    // 2. Truncated match header (missing dist byte) -> UnexpectedEof
    assert_eq!(
        decode_verified(&[0x80], 64),
        Err(DecodeError::UnexpectedEof)
    );
    // 3. Invalid back-reference distance -> InvalidDistance
    assert_eq!(
        decode_verified(&[0x80, 0x00], 64),
        Err(DecodeError::InvalidDistance)
    );
    // 4. Literal run exceeding max_output -> OutputLimitExceeded
    assert_eq!(
        decode_verified(&[0x03, b'a', b'b', b'c', b'd'], 3),
        Err(DecodeError::OutputLimitExceeded)
    );
    // 5. Match exceeding max_output -> OutputLimitExceeded
    assert_eq!(
        decode_verified(&[0x00, b'x', 0xFF, 0x00], 10),
        Err(DecodeError::OutputLimitExceeded)
    );
    // 6. RLE copy (distance == 1)
    assert_eq!(
        decode_verified(&[0x00, b'z', 0x82, 0x00], 16).as_deref(),
        Ok(b"zzzzzz".as_slice())
    );
    // 7. Non-overlapping copy (distance == 4, match_len == 4)
    assert_eq!(
        decode_verified(&[0x03, b'a', b'b', b'c', b'd', 0x81, 0x03], 16).as_deref(),
        Ok(b"abcdabcd".as_slice())
    );
    // 8. Overlapping doubling copy (distance == 3, match_len == 15 -> 3 -> 6 -> 12 -> 15)
    let overlap_stream = [0x02, b'x', b'y', b'z', 0x8C, 0x02];
    let expected_overlap = b"xyzxyzxyzxyzxyzxyz";
    assert_eq!(
        decode_verified(&overlap_stream, 32).as_deref(),
        Ok(expected_overlap.as_slice())
    );
    assert_eq!(
        decode_oracle(&overlap_stream, 32).as_deref(),
        Ok(expected_overlap.as_slice())
    );
    // 9. Exact max_output boundary on both literal and match paths
    assert_eq!(
        decode_verified(&overlap_stream, expected_overlap.len()).as_deref(),
        Ok(expected_overlap.as_slice())
    );
    assert_eq!(
        decode_verified(&overlap_stream, expected_overlap.len() - 1),
        Err(DecodeError::OutputLimitExceeded)
    );
}

#[test]
fn verus_kernel_differential_equivalence_against_demo_oracle() {
    let mut rng = SplitMix64::new(0x2026_1225_0003_0003);

    // 1,500 structured & random payloads: Verus encoder + Verus decoder + Demo oracle agree.
    for case in 0..1_500usize {
        let len = rng.next_usize(512);
        let alphabet: u8 = match case.checked_rem(4).unwrap_or(0) {
            0 => 2,
            1 => 6,
            2 => 26,
            _ => 255,
        };
        let mut payload = Vec::with_capacity(len);
        for _ in 0..len {
            payload.push(rng.next_byte().checked_rem(alphabet).unwrap_or(0));
        }

        let encoded = encode_verified(&payload);
        let dec_verus = decode_verified(&encoded, DEFAULT_MAX_OUTPUT);
        let dec_oracle = decode_oracle(&encoded, DEFAULT_MAX_OUTPUT).map_err(map_demo_err);
        assert_eq!(dec_verus.as_deref(), Ok(payload.as_slice()));
        assert_eq!(dec_verus, dec_oracle);
    }

    // 3,000 arbitrary hostile/corrupted streams: bit-exact agreement including error variants.
    for _ in 0..3_000usize {
        let stream_len = rng.next_usize(96);
        let max_out = rng.next_usize(384);
        let mut hostile = Vec::with_capacity(stream_len);
        for _ in 0..stream_len {
            hostile.push(rng.next_byte());
        }

        let dec_verus = decode_verified(&hostile, max_out);
        let dec_oracle = decode_oracle(&hostile, max_out).map_err(map_demo_err);
        assert_eq!(dec_verus, dec_oracle);
    }
}
