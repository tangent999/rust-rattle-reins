//! **PROTECTED SPECIFICATION ORACLE (`spec_*.rs`)**
//!
//! This module defines the ground-truth wire format and reference decoder for
//! our compact LZ-style byte stream codec.
//!
//! Architectural pattern adapted from `anthropics/rattle/examples/zlib`
//! (Apache-2.0, Copyright 2026 Anthropic PBC):
//! - Keep the specification tiny, obvious, and completely free of clever
//!   optimizations so a human reviewer can trust it by inspection.
//! - Every fast encoder/decoder implementation is tested (and optionally proved
//!   via Kani) against this single oracle.
//!
//! ## Wire Format
//! A stream is a sequence of tokens:
//! - **Literal run**: tag byte `b` with `0x00 <= b <= 0x7F` encodes
//!   `len = (b as usize) + 1` (1..=128) raw bytes immediately following the tag.
//! - **Back-reference match**: tag byte `b` with `0x80 <= b <= 0xFF` encodes
//!   `len = ((b & 0x7F) as usize) + 3` (3..=130), followed by a 1-byte distance
//!   `d` encoding `distance = (d as usize) + 1` (1..=256). Copies `len` bytes
//!   from `out.len() - distance` one byte at a time (so overlapping copies like
//!   `distance = 1` perform run-length repetition).

use reins_contracts::compile_assert;

/// Maximum literal bytes carried by a single literal-run token.
pub const MAX_LITERAL_RUN: usize = 128;

/// Minimum match length for a back-reference token.
pub const MIN_MATCH_LEN: usize = 3;

/// Maximum match length for a single back-reference token.
pub const MAX_MATCH_LEN: usize = 130;

/// Maximum lookback distance for a back-reference token.
pub const MAX_DISTANCE: usize = 256;

/// Hard output safety cap in bytes to prevent zip-bomb memory exhaustion
/// when decoding untrusted streams.
pub const DEFAULT_MAX_OUTPUT: usize = 16 * 1024 * 1024;

// Compile-time invariants on format constants (checked on every target).
const _: () = {
    compile_assert!(
        MAX_LITERAL_RUN == 128,
        "literal tag uses 7 bits (0..=127) + 1"
    );
    compile_assert!(MIN_MATCH_LEN == 3, "match must be at least 3 bytes");
    compile_assert!(
        MAX_MATCH_LEN == MIN_MATCH_LEN + 127,
        "match tag uses 7 bits + MIN_MATCH_LEN"
    );
    compile_assert!(MAX_DISTANCE == 256, "distance byte is 0..=255 + 1");
};

/// Errors produced while decoding a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Stream ended in the middle of a literal run or match header.
    UnexpectedEof,
    /// Match back-reference points before the start of decoded output.
    InvalidDistance,
    /// Decoded output would exceed the caller's configured `max_output` cap.
    OutputLimitExceeded,
}

/// Reference specification decoder ("Plain Oracle").
///
/// Intentionally written in the simplest possible style with zero cleverness.
/// Notice that even this reference code compiles cleanly under all workspace
/// `forbid` lints (no `unsafe`, no `.unwrap()`, no `slice[i]`, no silent overflow).
pub fn decode_oracle(stream: &[u8], max_output: usize) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::new();
    let mut rest = stream;

    while let Some((&tag, after_tag)) = rest.split_first() {
        if tag < 0x80 {
            let literal_len = usize::from(tag).saturating_add(1);
            let new_len = out
                .len()
                .checked_add(literal_len)
                .ok_or(DecodeError::OutputLimitExceeded)?;
            if new_len > max_output {
                return Err(DecodeError::OutputLimitExceeded);
            }
            let (literals, tail) = after_tag
                .split_at_checked(literal_len)
                .ok_or(DecodeError::UnexpectedEof)?;
            out.extend_from_slice(literals);
            rest = tail;
        } else {
            let match_len = usize::from(tag & 0x7F).saturating_add(MIN_MATCH_LEN);
            let (&dist_byte, tail) = after_tag.split_first().ok_or(DecodeError::UnexpectedEof)?;
            let distance = usize::from(dist_byte).saturating_add(1);
            if distance > out.len() {
                return Err(DecodeError::InvalidDistance);
            }
            let new_len = out
                .len()
                .checked_add(match_len)
                .ok_or(DecodeError::OutputLimitExceeded)?;
            if new_len > max_output {
                return Err(DecodeError::OutputLimitExceeded);
            }
            // Byte-by-byte copy handles overlapping matches (e.g. distance == 1).
            for _ in 0..match_len {
                let src_idx = out
                    .len()
                    .checked_sub(distance)
                    .ok_or(DecodeError::InvalidDistance)?;
                let byte = out
                    .get(src_idx)
                    .copied()
                    .ok_or(DecodeError::InvalidDistance)?;
                out.push(byte);
            }
            rest = tail;
        }
    }

    Ok(out)
}
