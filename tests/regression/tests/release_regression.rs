//! Release regression test suite (`cargo reins regression`).
//!
//! Intended to grow with every release: golden wire-format vectors, cross-crate
//! integration invariants, and CLI contract checks.

use reins_contracts::{BoundedUsize, NonEmptySlice, reins};
use reins_demo::spec_oracle::DEFAULT_MAX_OUTPUT;
use reins_demo::{DecodeError, FrameBuilder, Sealed, decode_fast, decode_oracle, encode_fast};
use reins_verus_kernel::{
    DecodeError as VerusDecodeError, VerifiedCsrMatrix, VerifiedIndexMap, VerifiedSortedVec,
    decode_verified, decode_zero_check, encode_verified, encode_zero_check, round_trip_verified,
    round_trip_zero_check,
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
    assert_eq!(
        decode_zero_check(golden_stream, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(b"abcabc".as_slice())
    );
}

#[test]
fn l3_verus_kernel_release_regression() {
    let payload = b"verus-l3-unbounded-deductive-proof-verus-l3-unbounded-deductive-proof";
    let encoded_l3 = encode_verified(payload);
    let encoded_zc = encode_zero_check(payload);
    assert_eq!(
        decode_oracle(&encoded_l3, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_oracle(&encoded_zc, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_verified(&encoded_l3, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_zero_check(&encoded_zc, DEFAULT_MAX_OUTPUT).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        round_trip_verified(payload).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        round_trip_zero_check(payload).as_deref(),
        Ok(payload.as_slice())
    );
    assert_eq!(
        decode_verified(&[0x80, 0x00], 16),
        Err(VerusDecodeError::InvalidDistance)
    );
    assert_eq!(
        decode_zero_check(&[0x80, 0x00], 16),
        Err(VerusDecodeError::InvalidDistance)
    );

    // L3+ zero-check performance kernels regression
    let idx_map = VerifiedIndexMap::new(vec![2, 0, 1, 2], 3).expect("valid index map");
    let table = [10u64, 20, 30];
    assert_eq!(idx_map.gather_sum_checked(&table), Some(90));
    assert_eq!(idx_map.gather_sum_zero_check(&table), Some(90));
    assert_eq!(idx_map.gather_sum_zero_check(&[10, 20]), None);

    let csr = VerifiedCsrMatrix::new(2, 3, vec![0, 2, 3], vec![0, 2, 1], vec![5, 7, 11])
        .expect("valid CSR");
    let x = [2u64, 3, 4];
    assert_eq!(csr.spmv_checked(&x), Some(vec![38, 33]));
    assert_eq!(csr.spmv_zero_check(&x), Some(vec![38, 33]));
    assert_eq!(csr.spmv_zero_check(&[1, 2]), None);

    let sorted = VerifiedSortedVec::new(vec![10, 20, 20, 40, 50]).expect("valid sorted vec");
    let queries = [5, 10, 20, 25, 50, 99];
    assert_eq!(
        sorted.batch_lower_bound_checked(&queries),
        vec![0, 0, 1, 3, 4, 5]
    );
    assert_eq!(
        sorted.batch_lower_bound_zero_check(&queries),
        vec![0, 0, 1, 3, 4, 5]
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
            "skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md",
            "crates/cargo-reins/templates/l0-l3-setup-and-zero-check.md",
        ),
        (
            "skills/rust-rattle-reins/references/lint-cheatsheet.md",
            "crates/cargo-reins/templates/lint-cheatsheet.md",
        ),
        (
            "skills/rust-rattle-reins/references/workflow.md",
            "crates/cargo-reins/templates/workflow.md",
        ),
        (
            "skills/rust-rattle-reins/references/performance.md",
            "crates/cargo-reins/templates/performance.md",
        ),
        (
            "skills/rust-rattle-reins/references/local-delivery.md",
            "crates/cargo-reins/templates/local-delivery.md",
        ),
        (
            "skills/rust-rattle-reins/references/acceptance.md",
            "crates/cargo-reins/templates/acceptance.md",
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

#[test]
fn standalone_kernel_oracle_matches_workspace_reference() -> std::io::Result<()> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let original = std::fs::read_to_string(crates.join("reins-demo/src/spec_oracle.rs"))?;
    let packaged =
        std::fs::read_to_string(crates.join("reins-verus-kernel/tests/common/spec_oracle.rs"))?;
    if !original.lines().eq(packaged.lines()) {
        return Err(std::io::Error::other(
            "Packaged decoder oracle differs from reins-demo",
        ));
    }
    Ok(())
}
