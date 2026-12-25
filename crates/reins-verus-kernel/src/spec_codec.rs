//! **PROTECTED VERUS SPECIFICATION (`spec_*.rs`)**
//!
//! Mathematical specification ("twin") of the compact LZ-style wire format
//! shared with `reins-demo::spec_oracle`. Protected by `reins.lock` (v3) and
//! `.github/CODEOWNERS`.
//!
//! Every `exec` function in this L3 kernel crate proves **unbounded** functional
//! correctness directly against [`decode_spec`] for all byte sequences of any length.

use vstd::prelude::*;

verus! {

/// Maximum literal bytes carried by a single literal-run token.
pub const MAX_LITERAL_RUN: usize = 128;

/// Minimum match length for a back-reference token.
pub const MIN_MATCH_LEN: usize = 3;

/// Maximum match length for a single back-reference token.
pub const MAX_MATCH_LEN: usize = 130;

/// Maximum lookback distance for a back-reference token.
pub const MAX_DISTANCE: usize = 256;

/// Hard output safety cap in bytes (16 MiB) matching `reins-demo::spec_oracle`.
pub const DEFAULT_MAX_OUTPUT: usize = 16 * 1024 * 1024;

/// Errors produced while decoding a stream (wire-compatible with `reins-demo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Stream ended in the middle of a literal run or match header.
    UnexpectedEof,
    /// Match back-reference points before the start of decoded output.
    InvalidDistance,
    /// Decoded output would exceed the caller's configured `max_output` cap.
    OutputLimitExceeded,
}

/// Mathematical view of `Result<Vec<u8>, DecodeError>` as `Result<Seq<u8>, DecodeError>`.
pub open spec fn spec_result_view(
    r: Result<Vec<u8>, DecodeError>,
) -> Result<Seq<u8>, DecodeError> {
    match r {
        Ok(v) => Ok(v@),
        Err(e) => Err(e),
    }
}

/// Byte-by-byte back-reference copy semantics (handles overlapping RLE matches).
pub open spec fn spec_copy_back(out: Seq<u8>, distance: nat, count: nat) -> Seq<u8>
    recommends
        distance >= 1,
        distance <= out.len(),
    decreases count,
{
    if count == 0 {
        out
    } else {
        let prev = spec_copy_back(out, distance, (count - 1) as nat);
        prev.push(prev[(prev.len() - distance) as int])
    }
}

/// Tail-recursive decoder specification starting at byte offset `pos` with
/// accumulated output `out`.
pub open spec fn decode_from(
    stream: Seq<u8>,
    pos: nat,
    out: Seq<u8>,
    max_output: nat,
) -> Result<Seq<u8>, DecodeError>
    decreases stream.len() - pos,
{
    if pos >= stream.len() {
        Ok(out)
    } else {
        let tag = stream[pos as int];
        if tag < 0x80u8 {
            let literal_len: nat = (tag as nat) + 1;
            if out.len() + literal_len > max_output {
                Err(DecodeError::OutputLimitExceeded)
            } else if pos + 1 + literal_len > stream.len() {
                Err(DecodeError::UnexpectedEof)
            } else {
                let literals = stream.subrange((pos + 1) as int, (pos + 1 + literal_len) as int);
                decode_from(stream, pos + 1 + literal_len, out + literals, max_output)
            }
        } else {
            let match_len: nat = ((tag & 0x7Fu8) as nat) + (MIN_MATCH_LEN as nat);
            if pos + 1 >= stream.len() {
                Err(DecodeError::UnexpectedEof)
            } else {
                let dist_byte = stream[(pos + 1) as int];
                let distance: nat = (dist_byte as nat) + 1;
                if distance > out.len() {
                    Err(DecodeError::InvalidDistance)
                } else if out.len() + match_len > max_output {
                    Err(DecodeError::OutputLimitExceeded)
                } else {
                    let next_out = spec_copy_back(out, distance, match_len);
                    decode_from(stream, pos + 2, next_out, max_output)
                }
            }
        }
    }
}

/// Top-level mathematical wire-format decoder specification.
pub open spec fn decode_spec(stream: Seq<u8>, max_output: nat) -> Result<Seq<u8>, DecodeError> {
    decode_from(stream, 0, Seq::empty(), max_output)
}

} // verus!
