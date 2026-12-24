//! Release regression test suite (`cargo reins regression`).
//!
//! Intended to grow with every release: golden wire-format vectors, cross-crate
//! integration invariants, and CLI contract checks.

use reins_contracts::{BoundedUsize, NonEmptySlice};
use reins_demo::spec_oracle::DEFAULT_MAX_OUTPUT;
use reins_demo::{DecodeError, FrameBuilder, Sealed, decode_fast, decode_oracle, encode_fast};

#[test]
fn golden_wire_format_compatibility() {
    // Golden encoded vector:
    //   [0x02, b'a', b'b', b'c'] -> 3 literals "abc"
    //   [0x80, 0x02]             -> match len=3, dist=3 -> repeats "abc"
    let golden_stream: &[u8] = &[0x02, b'a', b'b', b'c', 0x80, 0x02];
    assert_eq!(
        decode_oracle(golden_stream, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(b"abcabc".as_slice())
    );
    assert_eq!(
        decode_fast(golden_stream, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(b"abcabc".as_slice())
    );
}

#[test]
fn release_smoke_codec_and_frame_pipeline() {
    let payload = b"rust-rattle-reins-release-regression-payload-rust-rattle-reins";
    let compressed = encode_fast(payload);
    let decompressed = decode_fast(&compressed, DEFAULT_MAX_OUTPUT);
    assert_eq!(decompressed.as_deref(), Ok(payload.as_slice()));

    let mut frame = FrameBuilder::new(compressed.len());
    if let Some(non_empty) = NonEmptySlice::new(&compressed) {
        frame.push_non_empty(non_empty);
    }
    let sealed = frame.seal();
    assert!(sealed.is_some());
    if let Some(sealed_frame) = sealed {
        let verified = FrameBuilder::<Sealed>::verify_wire(sealed_frame.as_bytes());
        assert_eq!(verified, Some(compressed.as_slice()));
    }

    assert!(BoundedUsize::<1, 10>::new(0).is_none());
    assert!(BoundedUsize::<1, 10>::new(1).is_some());
    assert!(BoundedUsize::<1, 10>::new(10).is_some());
    assert!(BoundedUsize::<1, 10>::new(11).is_none());
    assert_eq!(
        decode_fast(&[0x80, 0x00], 16),
        Err(DecodeError::InvalidDistance)
    );
}
