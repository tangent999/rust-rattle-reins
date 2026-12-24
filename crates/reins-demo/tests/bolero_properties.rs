//! Unified Bolero property-testing / fuzzing / Kani verification harnesses.
//!
//! Each harness runs:
//! - Under `cargo test` on Linux, macOS, and Windows MSVC: `bolero::check!()`
//!   deterministic property testing & corpus replay.
//! - Under `cargo kani` on Linux, macOS, and WSL2: symbolic bounded model
//!   checking via Bolero's built-in Kani backend.
//! - Under `cargo bolero test` on Linux/macOS: coverage-guided fuzzing.
//! - Under `windows-gnu` (stock `rust-mingw` without MSYS2 binutils for
//!   `raw-dylib`): zero-dependency deterministic generator executing the exact
//!   same properties and test names so `reins.lock` test inventories stay
//!   identical across every toolchain.

use reins_contracts::NonEmptySlice;
use reins_demo::fast_codec::{decode_fast, encode_fast};
use reins_demo::spec_oracle::{DEFAULT_MAX_OUTPUT, DecodeError, decode_oracle};
use reins_demo::typestate::{FrameBuilder, Sealed, fnv1a_32};

fn check_round_trip_property(buf: &[u8; 2]) {
    let encoded = encode_fast(buf);
    let oracle = decode_oracle(&encoded, 8);
    let fast = decode_fast(&encoded, 8);

    assert_eq!(oracle.as_deref(), Ok(buf.as_slice()));
    assert_eq!(fast, oracle);
}

fn check_arbitrary_stream_property(input: &(u8, u8, u8)) {
    let &(kind, b0, b1) = input;
    match kind & 7 {
        0 => assert_eq!(decode_fast(&[], 4), decode_oracle(&[], 4)),
        1 => {
            let s = [0x00, b0];
            assert_eq!(decode_fast(&s, 4), decode_oracle(&s, 4));
        }
        2 => {
            let s = [0x01, b0, b1];
            assert_eq!(decode_fast(&s, 4), decode_oracle(&s, 4));
        }
        3 => {
            let s = [0x02, b0, b1];
            assert_eq!(decode_fast(&s, 4), decode_oracle(&s, 4));
        }
        4 => {
            let s = [0x01, b0, b1];
            assert_eq!(decode_fast(&s, 1), decode_oracle(&s, 1));
        }
        5 => {
            let s = [0x00, b0, 0x80, 0x00];
            assert_eq!(decode_fast(&s, 4), decode_oracle(&s, 4));
        }
        6 => {
            let s = [0x01, b0, b1, 0x80, 0x01];
            assert_eq!(decode_fast(&s, 5), decode_oracle(&s, 5));
        }
        _ => {
            let s = [0x00, b0, 0x80, 0x01];
            assert_eq!(decode_fast(&s, 4), decode_oracle(&s, 4));
        }
    }
}

fn check_frame_builder_property(buf: &[u8; 1]) {
    let mut builder = FrameBuilder::new(2);
    if let Some(non_empty) = NonEmptySlice::new(buf) {
        builder.push_non_empty(non_empty);
    }

    let verified = builder.seal().and_then(|sealed| {
        FrameBuilder::<Sealed>::verify_wire(sealed.as_bytes()).map(<[u8]>::to_vec)
    });
    assert_eq!(verified.as_deref(), Some(buf.as_slice()));
}

#[cfg(all(target_os = "windows", target_env = "gnu"))]
struct FallbackRng(u64);

#[cfg(all(target_os = "windows", target_env = "gnu"))]
impl FallbackRng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u8(&mut self) -> u8 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let [low, ..] = (z ^ (z >> 31)).to_le_bytes();
        low
    }

    fn next_bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        for slot in &mut out {
            *slot = self.next_u8();
        }
        out
    }
}

#[test]
#[cfg_attr(kani, kani::proof, kani::unwind(6))]
fn bolero_round_trip_and_oracle_equivalence() {
    #[cfg(not(all(target_os = "windows", target_env = "gnu")))]
    bolero::check!()
        .with_type::<[u8; 2]>()
        .for_each(check_round_trip_property);

    #[cfg(all(target_os = "windows", target_env = "gnu"))]
    {
        let mut rng = FallbackRng::new(0xB01E_0001);
        for _ in 0..512usize {
            let buf = rng.next_bytes::<2>();
            check_round_trip_property(&buf);
        }
    }
}

#[test]
#[cfg_attr(kani, kani::proof, kani::unwind(6))]
fn bolero_arbitrary_stream_decode_equivalence() {
    #[cfg(not(all(target_os = "windows", target_env = "gnu")))]
    bolero::check!()
        .with_type::<(u8, u8, u8)>()
        .for_each(check_arbitrary_stream_property);

    #[cfg(all(target_os = "windows", target_env = "gnu"))]
    {
        let mut rng = FallbackRng::new(0xB01E_0002);
        for _ in 0..512usize {
            let input = (rng.next_u8(), rng.next_u8(), rng.next_u8());
            check_arbitrary_stream_property(&input);
        }
    }
}

#[test]
#[cfg_attr(kani, kani::proof, kani::unwind(6))]
fn bolero_frame_builder_round_trip() {
    #[cfg(not(all(target_os = "windows", target_env = "gnu")))]
    bolero::check!()
        .with_type::<[u8; 1]>()
        .for_each(check_frame_builder_property);

    #[cfg(all(target_os = "windows", target_env = "gnu"))]
    {
        let mut rng = FallbackRng::new(0xB01E_0003);
        for _ in 0..512usize {
            let buf = rng.next_bytes::<1>();
            check_frame_builder_property(&buf);
        }
    }
}

#[test]
fn fnv1a_32_matches_standard_test_vectors() {
    // Official FNV-1a 32-bit reference test vectors.
    assert_eq!(fnv1a_32(b""), 0x811C_9DC5);
    assert_eq!(fnv1a_32(b"a"), 0xE40C_292C);
    assert_eq!(fnv1a_32(b"foobar"), 0xBF9C_F968);
}

#[test]
fn decode_fast_respects_exact_max_output_boundary() {
    // Literal "abc" (3 bytes) + match len=3, dist=3 -> total 6 bytes ("abcabc").
    let stream: &[u8] = &[0x02, b'a', b'b', b'c', 0x80, 0x02];
    assert_eq!(decode_fast(stream, 6).as_deref(), Ok(b"abcabc".as_slice()));
    assert_eq!(
        decode_fast(stream, 5),
        Err(DecodeError::OutputLimitExceeded)
    );
}

#[test]
fn encode_fast_compresses_multi_symbol_and_non_overlapping_matches() {
    // Exercises hash3 distinct slots, common_prefix_len (> 8-byte non-overlapping match),
    // and distance == MAX_DISTANCE (256) boundary.
    let mut payload = Vec::new();
    let pattern_a = b"alpha-0123456789-beta-";
    let pattern_b = b"gamma-abcdefghij-delta";
    for _ in 0..8usize {
        payload.extend_from_slice(pattern_a);
        payload.extend_from_slice(pattern_b);
    }

    let encoded = encode_fast(&payload);
    assert!(
        encoded.len() < payload.len().checked_div(3).unwrap_or(0),
        "expected strong multi-symbol compression, got {} bytes from {}",
        encoded.len(),
        payload.len()
    );
    assert_eq!(
        decode_oracle(&encoded, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_fast(&encoded, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
}
