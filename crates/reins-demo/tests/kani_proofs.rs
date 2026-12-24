//! Optional Kani formal verification proofs (`cargo kani` / `cargo reins verify --kani`).
//!
//! These harnesses compile to nothing on standard Cargo builds (keeping full
//! compatibility on Windows, macOS, and Linux) and activate automatically when
//! checked with AWS Kani on Linux, macOS, or Windows WSL2.

#[cfg(kani)]
mod kani_proofs {
    use reins_demo::fast_codec::{decode_fast, encode_fast};
    use reins_demo::spec_oracle::decode_oracle;

    #[kani::proof]
    #[kani::unwind(10)]
    fn prove_round_trip_small_inputs() {
        let len: usize = kani::any();
        kani::assume(len <= 8);

        let mut input = [0u8; 8];
        for i in 0..8 {
            input[i] = kani::any();
        }
        let slice = &input[..len];

        let encoded = encode_fast(slice);
        let decoded_oracle = decode_oracle(&encoded, 64);
        let decoded_fast = decode_fast(&encoded, 64);

        kani::assert(
            decoded_oracle.as_deref() == Ok(slice),
            "oracle must decode encode_fast output back to input",
        );
        kani::assert(
            decoded_fast == decoded_oracle,
            "decode_fast must agree with decode_oracle",
        );
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn prove_decode_equivalence_arbitrary_streams() {
        let len: usize = kani::any();
        kani::assume(len <= 6);
        let max_out: usize = kani::any();
        kani::assume(max_out <= 16);

        let mut stream = [0u8; 6];
        for i in 0..6 {
            stream[i] = kani::any();
        }
        let slice = &stream[..len];

        let r_oracle = decode_oracle(slice, max_out);
        let r_fast = decode_fast(slice, max_out);
        kani::assert(
            r_fast == r_oracle,
            "decode_fast and decode_oracle must be identical on all streams",
        );
    }
}
