//! **PROTECTED SPECIFICATION TESTS (`tests/spec_*.rs`)**
//!
//! Differential equivalence and round-trip theorem tests comparing the fast
//! implementation (`fast_codec`) against the Plain Oracle (`spec_oracle`).
//!
//! Protected by `cargo reins`: AI agents must NOT weaken or modify this file
//! to make broken implementations pass.

use reins_contracts::NonEmptySlice;
use reins_demo::fast_codec::{decode_fast, encode_fast};
use reins_demo::spec_oracle::{DEFAULT_MAX_OUTPUT, DecodeError, decode_oracle};
use reins_demo::typestate::{FrameBuilder, Sealed};

/// Deterministic SplitMix64 PRNG (zero dependencies, identical across all
/// platforms and architectures).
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

#[test]
fn round_trip_edge_cases() {
    let cases: &[&[u8]] = &[
        b"",
        b"a",
        b"ab",
        b"abc",
        b"aaaaaaaaaa",
        b"abababababababababababab",
        b"the quick brown fox jumps over the lazy dog; the quick brown fox jumps!",
    ];

    for &input in cases {
        let encoded = encode_fast(input);
        let oracle_out = decode_oracle(&encoded, DEFAULT_MAX_OUTPUT);
        let fast_out = decode_fast(&encoded, DEFAULT_MAX_OUTPUT);
        assert_eq!(oracle_out.as_deref(), Ok(input));
        assert_eq!(fast_out, oracle_out);
    }

    // Long repetitive input (> MAX_MATCH_LEN and > MAX_LITERAL_RUN)
    let long_rle = vec![0x42u8; 4096];
    let encoded_rle = encode_fast(&long_rle);
    assert!(
        encoded_rle.len() < 200,
        "expected strong compression on repetitive data, got {} bytes",
        encoded_rle.len()
    );
    assert_eq!(
        decode_oracle(&encoded_rle, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(long_rle.as_slice())
    );
    assert_eq!(
        decode_fast(&encoded_rle, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(long_rle.as_slice())
    );

    // Long incompressible input (> MAX_LITERAL_RUN)
    let mut rng = SplitMix64::new(0xDEAD_BEEF_CAFE_BABE);
    let mut random_buf = Vec::with_capacity(1024);
    for _ in 0..1024 {
        random_buf.push(rng.next_byte());
    }
    let encoded_rand = encode_fast(&random_buf);
    assert_eq!(
        decode_oracle(&encoded_rand, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(random_buf.as_slice())
    );
    assert_eq!(
        decode_fast(&encoded_rand, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(random_buf.as_slice())
    );
}

#[test]
fn differential_fuzz_round_trip_and_decoder_equivalence() {
    let mut rng = SplitMix64::new(0x2026_1224_0001_0001);

    // 1. 2,000 structured & random payloads: encode_fast -> decode_oracle == decode_fast == input
    for case in 0..2_000usize {
        let len = rng.next_usize(600);
        let alphabet: u8 = match case.checked_rem(4).unwrap_or(0) {
            0 => 2,   // heavily repetitive (exercises overlapping RLE & short-distance copies)
            1 => 8,   // moderate repetition (exercises hash-chain matches)
            2 => 26,  // text-like
            _ => 255, // high entropy (exercises literal-run chunking)
        };

        let mut payload = Vec::with_capacity(len);
        for _ in 0..len {
            let b = rng.next_byte().checked_rem(alphabet).unwrap_or(0);
            payload.push(b);
        }

        let encoded = encode_fast(&payload);
        let dec_oracle = decode_oracle(&encoded, DEFAULT_MAX_OUTPUT);
        let dec_fast = decode_fast(&encoded, DEFAULT_MAX_OUTPUT);

        assert_eq!(dec_oracle.as_deref(), Ok(payload.as_slice()));
        assert_eq!(dec_fast, dec_oracle);
    }

    // 2. 4,000 arbitrary corrupted/hostile streams: decode_fast MUST match decode_oracle
    //    bit-for-bit, including exact error variants and output limit enforcement!
    for _ in 0..4_000usize {
        let stream_len = rng.next_usize(128);
        let max_out = rng.next_usize(512);
        let mut hostile = Vec::with_capacity(stream_len);
        for _ in 0..stream_len {
            hostile.push(rng.next_byte());
        }

        let dec_oracle = decode_oracle(&hostile, max_out);
        let dec_fast = decode_fast(&hostile, max_out);
        assert_eq!(dec_fast, dec_oracle);
    }
}

#[test]
fn decode_error_variants_are_exact() {
    // Truncated literal run (tag=5 means 6 literal bytes expected, only 2 provided)
    assert_eq!(
        decode_oracle(&[5, b'a', b'b'], 64),
        Err(DecodeError::UnexpectedEof)
    );
    assert_eq!(
        decode_fast(&[5, b'a', b'b'], 64),
        Err(DecodeError::UnexpectedEof)
    );

    // Match pointing before start of output
    assert_eq!(
        decode_oracle(&[0x80, 0x00], 64),
        Err(DecodeError::InvalidDistance)
    );
    assert_eq!(
        decode_fast(&[0x80, 0x00], 64),
        Err(DecodeError::InvalidDistance)
    );

    // Output cap exceeded by RLE expansion
    assert_eq!(
        decode_oracle(&[0, b'x', 0xFF, 0x00], 10),
        Err(DecodeError::OutputLimitExceeded)
    );
    assert_eq!(
        decode_fast(&[0, b'x', 0xFF, 0x00], 10),
        Err(DecodeError::OutputLimitExceeded)
    );
}

#[test]
fn typestate_frame_protocol_works() {
    assert!(NonEmptySlice::<u8>::new(b"").is_none());

    let mut builder = FrameBuilder::new(16);
    let chunk = NonEmptySlice::new(b"hello ").expect("non-empty literal slice");
    builder.push_non_empty(chunk);
    builder.push_bytes(b"rattle-reins");

    let frame = builder.seal().expect("frame sealing must succeed");
    let wire = frame.as_bytes();
    assert_eq!(
        FrameBuilder::<Sealed>::verify_wire(wire),
        Some(b"hello rattle-reins".as_slice())
    );

    // Corrupting a single bit must fail verification.
    let mut tampered = frame.into_bytes();
    let last = tampered
        .last_mut()
        .expect("sealed wire frame must be non-empty");
    *last ^= 0x01;
    assert_eq!(FrameBuilder::<Sealed>::verify_wire(&tampered), None);
}
