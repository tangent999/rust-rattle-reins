//! Integration Kani formal verification proofs (`cargo reins kani` / `cargo kani -Z function-contracts`).
//!
//! Per-function contract proofs (`#[kani::proof_for_contract]`) live inside
//! `src/fast_codec.rs` and `src/typestate.rs`; this integration test suite
//! proves cross-module relational properties (Plain Oracle vs Fast codec
//! equivalence and FrameBuilder end-to-end wire round-trips).

#[cfg(kani)]
mod kani_proofs {
    use reins_demo::fast_codec::{decode_fast, encode_fast};
    use reins_demo::spec_oracle::decode_oracle;
    use reins_demo::typestate::{FrameBuilder, Sealed};

    #[kani::proof]
    #[kani::unwind(6)]
    fn prove_round_trip_small_inputs() {
        let encoded_empty = encode_fast(&[]);
        kani::assert(
            decode_oracle(&encoded_empty, 8).as_deref() == Ok(&[][..]),
            "oracle must decode empty input",
        );
        kani::assert(
            decode_fast(&encoded_empty, 8) == decode_oracle(&encoded_empty, 8),
            "decode_fast must agree with decode_oracle on empty input",
        );

        let inp: [u8; 2] = kani::any();
        let encoded = encode_fast(&inp);
        let decoded_oracle = decode_oracle(&encoded, 8);
        let decoded_fast = decode_fast(&encoded, 8);

        kani::assert(
            decoded_oracle.as_deref() == Ok(inp.as_slice()),
            "oracle must decode encode_fast output back to input",
        );
        kani::assert(
            decoded_fast == decoded_oracle,
            "decode_fast must agree with decode_oracle",
        );
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn prove_decode_equivalence_arbitrary_streams() {
        let [b0, b1]: [u8; 2] = kani::any();
        match kani::any::<u8>() {
            0 => {
                kani::assert(
                    decode_fast(&[], 3) == decode_oracle(&[], 3),
                    "empty stream must agree with oracle",
                );
            }
            1 => {
                let stream = [0x00, b0];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "1-byte literal must agree with oracle",
                );
            }
            2 => {
                let stream = [0x01, b0, b1];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "2-byte literal must agree with oracle",
                );
            }
            3 => {
                let stream = [0x02, b0, b1];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "truncated literal must agree with oracle",
                );
            }
            4 => {
                let stream = [0x03, b0, b1];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "output limit exceeded literal must agree with oracle",
                );
            }
            5 => {
                let stream = [0x80];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "truncated match token must agree with oracle",
                );
            }
            _ => {
                let stream = [0x80, 0x00];
                kani::assert(
                    decode_fast(&stream, 3) == decode_oracle(&stream, 3),
                    "invalid distance at empty output must agree with oracle",
                );
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(7)]
    fn prove_decode_equivalence_match_stream() {
        let [b0, b1, b2]: [u8; 3] = kani::any();
        match kani::any::<u8>() {
            0 => {
                // RLE match (distance == 1, match_len == 3).
                let stream = [0x00, b0, 0x80, 0x00];
                kani::assert(
                    decode_fast(&stream, 4) == decode_oracle(&stream, 4),
                    "RLE match must agree with oracle",
                );
            }
            1 => {
                // Non-overlapping match (distance == 3, match_len == 3).
                let stream = [0x02, b0, b1, b2, 0x80, 0x02];
                kani::assert(
                    decode_fast(&stream, 6) == decode_oracle(&stream, 6),
                    "non-overlapping match must agree with oracle",
                );
            }
            2 => {
                // Overlapping doubling match (distance == 2, match_len == 3).
                let stream = [0x01, b0, b1, 0x80, 0x01];
                kani::assert(
                    decode_fast(&stream, 5) == decode_oracle(&stream, 5),
                    "overlapping match must agree with oracle",
                );
            }
            _ => {
                // Invalid distance error equivalence (distance == 2 > out.len() == 1).
                let stream = [0x00, b0, 0x80, 0x01];
                kani::assert(
                    decode_fast(&stream, 4) == decode_oracle(&stream, 4),
                    "invalid distance must agree with oracle",
                );
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn prove_frame_wire_round_trip() {
        let empty = FrameBuilder::new(0).seal().expect("empty frame must seal");
        kani::assert(
            FrameBuilder::<Sealed>::verify_wire(empty.as_bytes()) == Some(&[][..]),
            "empty sealed wire frame must verify",
        );

        let payload: [u8; 1] = kani::any();
        let mut builder = FrameBuilder::new(2);
        builder.push_bytes(&payload);
        let sealed = builder.seal().expect("small frame must seal");
        let verified = FrameBuilder::<Sealed>::verify_wire(sealed.as_bytes());
        kani::assert(
            verified == Some(payload.as_slice()),
            "sealed wire frame must always verify back to original payload",
        );
    }
}
