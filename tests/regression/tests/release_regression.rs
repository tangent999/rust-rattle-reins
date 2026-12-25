//! Release regression test suite (`cargo reins regression`).
//!
//! Intended to grow with every release: golden wire-format vectors, cross-crate
//! integration invariants, and CLI contract checks.

use reins_contracts::{BoundedUsize, NonEmptySlice, reins};
use reins_demo::spec_oracle::DEFAULT_MAX_OUTPUT;
use reins_demo::{DecodeError, FrameBuilder, Sealed, decode_fast, decode_oracle, encode_fast};
use reins_verus_kernel::{
    DecodeError as VerusDecodeError, decode_verified, encode_verified, round_trip_verified,
};

#[reins::requires(val < 100)]
#[reins::ensures(|ret| *ret == val.saturating_add(1))]
fn regression_contract_fn(val: usize) -> usize {
    val.saturating_add(1)
}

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
    assert_eq!(
        decode_verified(golden_stream, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(b"abcabc".as_slice())
    );
}

#[test]
fn l3_verus_kernel_release_regression() {
    let payload = b"verus-l3-unbounded-deductive-proof-verus-l3-unbounded-deductive-proof";
    let encoded_l3 = encode_verified(payload);
    assert_eq!(
        decode_oracle(&encoded_l3, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_verified(&encoded_l3, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        round_trip_verified(payload).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_verified(&[0x80, 0x00], 16),
        Err(VerusDecodeError::InvalidDistance)
    );
}

#[test]
fn release_smoke_codec_and_frame_pipeline() {
    let payload = b"rust-rattle-reins-release-regression-payload-rust-rattle-reins";
    let compressed = encode_fast(payload);
    let decompressed = decode_fast(&compressed, DEFAULT_MAX_OUTPUT);
    assert_eq!(decompressed.as_deref(), Ok(payload.as_slice()));

    let mut frame = FrameBuilder::new(compressed.len());
    let non_empty = NonEmptySlice::new(&compressed).expect("compressed payload must be non-empty");
    frame.push_non_empty(non_empty);
    let sealed_frame = frame.seal().expect("frame sealing must succeed");
    let verified = FrameBuilder::<Sealed>::verify_wire(sealed_frame.as_bytes());
    assert_eq!(verified, Some(compressed.as_slice()));

    assert!(BoundedUsize::<1, 10>::new(0).is_none());
    assert!(BoundedUsize::<1, 10>::new(1).is_some());
    assert!(BoundedUsize::<1, 10>::new(10).is_some());
    assert!(BoundedUsize::<1, 10>::new(11).is_none());
    assert_eq!(
        decode_fast(&[0x80, 0x00], 16),
        Err(DecodeError::InvalidDistance)
    );
    assert_eq!(regression_contract_fn(41), 42);
    // Regression check: huge capacity hint must never panic (caught by Kani L2 audit).
    let huge_hint_frame = FrameBuilder::new(usize::MAX);
    let sealed_empty = huge_hint_frame.seal().expect("empty frame must seal");
    assert_eq!(
        FrameBuilder::<Sealed>::verify_wire(sealed_empty.as_bytes()),
        Some(b"".as_slice())
    );
}

#[test]
fn skills_and_templates_stay_in_sync() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root above tests/regression");

    let pairs = [
        (
            "skills/rust-rattle-reins/SKILL.md",
            "crates/cargo-reins/templates/SKILL.md",
        ),
        (
            "skills/rust-rattle-reins/references/lint-cheatsheet.md",
            "crates/cargo-reins/templates/lint-cheatsheet.md",
        ),
        (
            "skills/rust-rattle-reins/references/workflow.md",
            "crates/cargo-reins/templates/workflow.md",
        ),
        ("clippy.toml", "crates/cargo-reins/templates/clippy.toml"),
    ];

    for (canonical, template) in pairs {
        let a = std::fs::read_to_string(root.join(canonical))
            .expect("read canonical file")
            .replace("\r\n", "\n");
        let b = std::fs::read_to_string(root.join(template))
            .expect("read template file")
            .replace("\r\n", "\n");
        assert_eq!(
            a, b,
            "template drift detected: `{template}` diverged from `{canonical}`"
        );
    }
}
