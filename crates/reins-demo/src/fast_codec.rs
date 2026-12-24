//! High-performance, AI-governed L2 codec implementation.
//!
//! Demonstrates three Rattle-inspired patterns in 100% portable, Safe Rust
//! (works identically on Windows, macOS, and Linux across x86-64 and ARM64):
//!
//! 1. **Heuristics vs. Narrow Validator Split** (adapted from
//!    `anthropics/rattle/examples/zlib`, Apache-2.0):
//!    - [`HashWindowHeuristic`] proposes candidate `(distance, len)` matches
//!      using a compact hash table. It carries **zero correctness obligation** —
//!      a suboptimal or even buggy heuristic can only hurt compression ratio,
//!      never corrupt output!
//!    - [`ValidatedEmitter`] is a tiny, narrow state machine that verifies every
//!      proposed match against the actual input slice before emitting tokens.
//! 2. **Zero-unchecked-indexing, zero-overflow, zero-panic code with minimal fallbacks**:
//!    - Passes every workspace `forbid` lint (`unsafe_code`, `indexing_slicing`,
//!      `arithmetic_side_effects`, `unwrap_used`, `cast_possible_truncation`, etc.).
//!    - Uses slice combinators (`as_chunks::<8>()`, `chunks`, `split_at_checked`)
//!      to eliminate unreachable silent fallback branches while keeping tight,
//!      auto-vectorized loops.
//! 3. **Kani Native Function Contracts (`#[reins::requires]`, `#[reins::ensures]`)**:
//!    - Lowered to `#[kani::requires]` / `#[kani::ensures]` under
//!      `cargo kani -Z function-contracts`, checked on every return path in
//!      debug/test builds, and compiled to zero instructions in `--release`.

use reins_contracts::{BoundedUsize, invariant, reins};

use crate::spec_oracle::{
    DecodeError, MAX_DISTANCE, MAX_LITERAL_RUN, MAX_MATCH_LEN, MIN_MATCH_LEN,
};

/// Size of the hash table used by the untrusted match-finding heuristic.
const HASH_TABLE_SIZE: usize = 256;

/// A candidate back-reference proposed by the untrusted search heuristic.
#[derive(Debug, Clone, Copy)]
struct MatchProposal {
    distance: usize,
    max_len: usize,
}

/// **Untrusted Heuristic Layer**: proposes candidate match positions quickly.
///
/// Even if an AI agent aggressively rewrites this hash function or probing
/// strategy for speed, it **cannot** break codec correctness because every
/// proposal must pass through [`ValidatedEmitter::try_emit_match`].
struct HashWindowHeuristic {
    /// Stores `position + 1` (so `0` means empty slot without `Option` overhead).
    head: [usize; HASH_TABLE_SIZE],
}

impl HashWindowHeuristic {
    #[inline]
    const fn new() -> Self {
        Self {
            head: [0; HASH_TABLE_SIZE],
        }
    }

    #[inline]
    #[reins::ensures(|ret| *ret < HASH_TABLE_SIZE)]
    fn hash3(b0: u8, b1: u8, b2: u8) -> usize {
        let mixed = u32::from(b0)
            .wrapping_mul(0x1E35_A7BD)
            .wrapping_add(u32::from(b1).wrapping_mul(0x9E37_79B1))
            .wrapping_add(u32::from(b2).wrapping_mul(0x85EB_CA77));
        let [top, ..] = mixed.to_be_bytes();
        usize::from(top)
    }

    /// Looks up a candidate prior position for `input[pos..]` and updates the
    /// hash table with `pos`.
    #[inline]
    fn propose_and_record(&mut self, input: &[u8], pos: usize) -> Option<MatchProposal> {
        let window = input.get(pos..)?.get(..MIN_MATCH_LEN)?;
        let (&b0, rest) = window.split_first()?;
        let (&b1, rest) = rest.split_first()?;
        let (&b2, _) = rest.split_first()?;

        let slot_idx = Self::hash3(b0, b1, b2);
        let slot = self.head.get_mut(slot_idx)?;
        let prev_plus_one = *slot;
        *slot = pos.saturating_add(1);

        if prev_plus_one == 0 {
            return None;
        }
        let prev_pos = prev_plus_one.checked_sub(1)?;
        let distance = pos.checked_sub(prev_pos)?;
        if distance == 0 || distance > MAX_DISTANCE {
            return None;
        }
        let remaining = input.len().checked_sub(pos)?;
        Some(MatchProposal {
            distance,
            max_len: remaining.min(MAX_MATCH_LEN),
        })
    }
}

/// Counts how many leading bytes match between two slices using 8-byte chunks
/// for high throughput while remaining 100% safe, portable, and free of dead
/// silent-fallback branches.
#[inline]
#[reins::ensures(|ret| *ret <= a.len() && *ret <= b.len() && *ret <= limit)]
fn common_prefix_len(a: &[u8], b: &[u8], limit: usize) -> usize {
    let max_n = a.len().min(b.len()).min(limit);
    let chunk_count = max_n.wrapping_shr(3);
    let mut matched: usize = 0;

    let (a_chunks, _) = a.as_chunks::<8>();
    let (b_chunks, _) = b.as_chunks::<8>();

    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()).take(chunk_count) {
        if ac == bc {
            matched = matched.saturating_add(8);
        } else {
            for (&x, &y) in ac.iter().zip(bc.iter()) {
                if x != y {
                    return matched;
                }
                matched = matched.saturating_add(1);
            }
        }
    }

    for (&x, &y) in a
        .iter()
        .skip(matched)
        .zip(b.iter().skip(matched))
        .take(max_n.saturating_sub(matched))
    {
        if x != y {
            break;
        }
        matched = matched.saturating_add(1);
    }

    matched
}

/// **Narrow Validated Emitter Layer**: the ONLY component allowed to write
/// encoded tokens.
///
/// Mirrors `Blocks` in `anthropics/rattle/examples/zlib`: every emitted literal
/// or match is checked against `input` at the current cursor `pos`, guaranteeing
/// that `decode_oracle(out)` always reconstructs `input[..pos]`.
struct ValidatedEmitter<'a> {
    input: &'a [u8],
    pos: usize,
    pending_literals_start: usize,
    out: Vec<u8>,
}

impl<'a> ValidatedEmitter<'a> {
    fn new(input: &'a [u8]) -> Self {
        let initial_cap = if input.is_empty() {
            0
        } else {
            input.len().saturating_add(1)
        };
        Self {
            input,
            pos: 0,
            pending_literals_start: 0,
            out: Vec::with_capacity(initial_cap),
        }
    }

    #[inline]
    const fn pos(&self) -> usize {
        self.pos
    }

    /// Flushes any accumulated literal bytes in chunks of at most `MAX_LITERAL_RUN`.
    ///
    /// Uses `slice::chunks(MAX_LITERAL_RUN)` so every yielded chunk has length
    /// `1..=128`, eliminating unreachable `split_at_checked` and `u8::try_from`
    /// silent-skip branches.
    fn flush_literals(&mut self) {
        let Some(pending) = self.input.get(self.pending_literals_start..self.pos) else {
            return;
        };

        for chunk in pending.chunks(MAX_LITERAL_RUN) {
            // `chunk.len()` is guaranteed in `1..=128`, so `chunk.len() - 1` is `0..=127`.
            let [tag, ..] = chunk.len().saturating_sub(1).to_le_bytes();
            invariant!(tag < 0x80);
            self.out.push(tag);
            self.out.extend_from_slice(chunk);
        }

        self.pending_literals_start = self.pos;
        invariant!(self.pending_literals_start == self.pos);
    }

    /// Accepts one literal byte and advances `pos` by 1.
    #[inline]
    #[reins::requires(self.pos < self.input.len())]
    fn emit_literal(&mut self) {
        self.pos = self.pos.saturating_add(1);
    }

    /// Validates an untrusted [`MatchProposal`] against actual input bytes.
    ///
    /// Returns `Some(matched_len)` if a valid match of length `>= MIN_MATCH_LEN`
    /// was verified and emitted; otherwise returns `None` and leaves `pos`
    /// unchanged so the caller falls back to emitting a literal.
    fn try_emit_match(&mut self, proposal: MatchProposal) -> Option<usize> {
        let dist = BoundedUsize::<1, MAX_DISTANCE>::new(proposal.distance)?;
        let src_start = self.pos.checked_sub(dist.get())?;
        let limit = proposal
            .max_len
            .min(MAX_MATCH_LEN)
            .min(self.input.len().checked_sub(self.pos)?);

        // Verify actual byte equality (supports overlapping RLE matches too).
        let matched = if dist.get() >= limit {
            let src = self.input.get(src_start..)?;
            let cur = self.input.get(self.pos..)?;
            common_prefix_len(src, cur, limit)
        } else {
            let mut m: usize = 0;
            while m < limit {
                let s_idx = src_start.checked_add(m)?;
                let c_idx = self.pos.checked_add(m)?;
                let &sb = self.input.get(s_idx)?;
                let &cb = self.input.get(c_idx)?;
                if sb != cb {
                    break;
                }
                m = m.saturating_add(1);
            }
            m
        };

        let valid_len = BoundedUsize::<MIN_MATCH_LEN, MAX_MATCH_LEN>::new(matched)?;

        // Validated! Flush pending literals, then emit the 2-byte match token.
        self.flush_literals();
        let [len_code, ..] = valid_len.get().saturating_sub(MIN_MATCH_LEN).to_le_bytes();
        let [dist_code, ..] = dist.get().saturating_sub(1).to_le_bytes();
        invariant!(len_code < 0x80);
        self.out.push(0x80u8.saturating_add(len_code));
        self.out.push(dist_code);

        self.pos = self.pos.checked_add(valid_len.get())?;
        self.pending_literals_start = self.pos;

        invariant!(self.pos <= self.input.len());
        Some(valid_len.get())
    }

    #[reins::ensures(|ret| ret.is_empty() == old(self.input.is_empty()))]
    fn finish(mut self) -> Vec<u8> {
        self.flush_literals();
        invariant!(self.pos == self.input.len());
        self.out
    }
}

/// Fast, verified-architecture encoder for the [`crate::spec_oracle`] wire format.
///
/// Guarantees:
/// - Never panics, never overflows, never performs unchecked indexing, zero `unsafe`.
/// - Empty input produces empty output; non-empty input produces non-empty output
///   bounded above by `2 * input.len()`.
/// - Output always decodes back to `input` under [`crate::spec_oracle::decode_oracle`].
#[must_use]
#[reins::ensures(|ret| ret.is_empty() == input.is_empty() && ret.len() <= input.len().saturating_mul(2))]
pub fn encode_fast(input: &[u8]) -> Vec<u8> {
    let mut heuristic = HashWindowHeuristic::new();
    let mut emitter = ValidatedEmitter::new(input);

    while emitter.pos() < input.len() {
        let cur_pos = emitter.pos();
        invariant!(cur_pos < input.len());

        let emitted_match = heuristic
            .propose_and_record(input, cur_pos)
            .and_then(|proposal| emitter.try_emit_match(proposal));

        if let Some(matched_len) = emitted_match {
            // Advance hash table lightly for better compression on subsequent bytes.
            if let Some(next_pos) = cur_pos.checked_add(1)
                && next_pos < emitter.pos()
            {
                let _: Option<MatchProposal> = heuristic.propose_and_record(input, next_pos);
            }
            invariant!(matched_len >= MIN_MATCH_LEN);
        } else {
            emitter.emit_literal();
        }
    }

    emitter.finish()
}

/// Fast, zero-panic decoder equivalent to [`crate::spec_oracle::decode_oracle`].
///
/// Uses bulk `extend_from_within` for non-overlapping matches and doubling-block
/// expansion for overlapping matches (like RLE `distance == 1`) instead of
/// naive byte-by-byte copies, while guaranteeing bit-exact equivalence to the
/// Plain Oracle on all valid and invalid inputs.
#[reins::ensures(|ret| match ret {
    Ok(out) => out.len() <= max_output,
    Err(_) => true,
})]
pub fn decode_fast(stream: &[u8], max_output: usize) -> Result<Vec<u8>, DecodeError> {
    let initial_cap = stream.len().min(max_output);
    let mut out = Vec::with_capacity(initial_cap);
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
            let start = out
                .len()
                .checked_sub(distance)
                .ok_or(DecodeError::InvalidDistance)?;
            let target_len = out
                .len()
                .checked_add(match_len)
                .ok_or(DecodeError::OutputLimitExceeded)?;
            if target_len > max_output {
                return Err(DecodeError::OutputLimitExceeded);
            }

            if distance == 1 {
                // Fast path for RLE repetition (e.g. runs of zeros or spaces).
                let byte = out
                    .get(start)
                    .copied()
                    .ok_or(DecodeError::InvalidDistance)?;
                out.resize(target_len, byte);
            } else if distance >= match_len {
                // Non-overlapping match: single bulk memcpy via `extend_from_within`.
                let end = start
                    .checked_add(match_len)
                    .ok_or(DecodeError::OutputLimitExceeded)?;
                out.extend_from_within(start..end);
            } else {
                // Overlapping match: exponential doubling copies reduce loop iterations
                // from O(match_len) to O(log(match_len)).
                let mut remaining = match_len;
                let mut chunk_size = distance;
                while remaining > 0 {
                    let take = remaining.min(chunk_size);
                    let end = start
                        .checked_add(take)
                        .ok_or(DecodeError::OutputLimitExceeded)?;
                    out.extend_from_within(start..end);
                    remaining = remaining.saturating_sub(take);
                    chunk_size = chunk_size.saturating_mul(2);
                }
            }

            invariant!(out.len() == target_len);
            rest = tail;
        }
    }

    Ok(out)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof_for_contract(HashWindowHeuristic::hash3)]
    fn verify_hash3_contract() {
        let b0: u8 = kani::any();
        let b1: u8 = kani::any();
        let b2: u8 = kani::any();
        let _: usize = HashWindowHeuristic::hash3(b0, b1, b2);
    }

    #[kani::proof_for_contract(common_prefix_len)]
    #[kani::unwind(9)]
    fn verify_common_prefix_len_contract() {
        let a: [u8; 9] = kani::any();
        let b: [u8; 9] = kani::any();
        let _: usize = common_prefix_len(&a, &b, 9);
    }

    /// Demonstrates modular verification via `#[kani::stub_verified]`: callers
    /// of `common_prefix_len` rely on its proven contract instead of re-unrolling
    /// its loop body.
    #[kani::proof]
    #[kani::stub_verified(common_prefix_len)]
    fn verify_caller_with_stubbed_common_prefix() {
        let a: [u8; 16] = kani::any();
        let b: [u8; 16] = kani::any();
        let limit: usize = kani::any();
        kani::assume(limit <= 16);

        let matched = common_prefix_len(&a, &b, limit);
        kani::assert(
            matched <= limit,
            "stubbed contract must guarantee bound <= limit",
        );
        kani::assert(
            matched <= a.len(),
            "stubbed contract must guarantee bound <= a.len()",
        );
    }

    #[kani::proof_for_contract(encode_fast)]
    #[kani::stub_verified(HashWindowHeuristic::hash3)]
    #[kani::stub_verified(common_prefix_len)]
    #[kani::unwind(4)]
    fn verify_encode_fast_contract() {
        if kani::any() {
            let _: Vec<u8> = encode_fast(&[]);
        } else {
            let two: [u8; 2] = kani::any();
            let _: Vec<u8> = encode_fast(&two);
        }
    }

    #[kani::proof_for_contract(decode_fast)]
    #[kani::unwind(4)]
    fn verify_decode_fast_contract() {
        let [b0, b1, b2]: [u8; 3] = kani::any();
        match kani::any::<u8>() {
            0 => {
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&[], 0);
            }
            1 => {
                // Valid 2-byte literal run.
                let stream = [0x01, b0, b1];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 4);
            }
            2 => {
                // OutputLimitExceeded on literal run.
                let stream = [0x01, b0, b1];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 1);
            }
            3 => {
                // Truncated literal (UnexpectedEof).
                let stream = [0x02, b0, b1];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 4);
            }
            4 => {
                // RLE match (distance == 1, match_len == 3 -> out.resize).
                let stream = [0x00, b0, 0x80, 0x00];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 4);
            }
            5 => {
                // Non-overlapping match (distance == 3 == match_len -> extend_from_within).
                let stream = [0x02, b0, b1, b2, 0x80, 0x02];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 6);
            }
            6 => {
                // Overlapping match (distance == 2 < match_len == 3 -> doubling loop).
                let stream = [0x01, b0, b1, 0x80, 0x01];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 5);
            }
            _ => {
                // Invalid back-reference distance (distance == 2 > out.len() == 1).
                let stream = [0x00, b0, 0x80, 0x01];
                let _: Result<Vec<u8>, DecodeError> = decode_fast(&stream, 4);
            }
        }
    }
}
