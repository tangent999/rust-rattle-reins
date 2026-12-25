//! Unbounded Verus-proved encoder (`encode_verified`) and round-trip theorem
//! (`round_trip_verified`).
//!
//! Mirrors `anthropics/rattle/examples/zlib/blocks`:
//! - **Untrusted Heuristic (`HashWindowHeuristic`)**: proposes candidate back-reference
//!   positions using a 256-entry hash table with **zero functional correctness obligation**.
//! - **Narrow Verified Emitter (`ValidatedEmitter`)**: verifies every candidate match
//!   against actual input bytes and maintains the ghost invariant that `decode_spec(out@)`
//!   always reconstructs `input@[0..pending_start]` within `2 * pending_start` bytes.

use vstd::prelude::*;

use crate::decode_kernel::decode_verified;
use crate::spec_codec::{DecodeError, MAX_DISTANCE, MAX_LITERAL_RUN, MAX_MATCH_LEN, MIN_MATCH_LEN};
#[cfg(verus_only)]
use crate::spec_codec::{decode_from, decode_spec, spec_copy_back, spec_result_view};

verus! {

const HASH_TABLE_SIZE: usize = 256;

/// Shifting the offset by `prefix.len()` into `prefix + suffix` yields the same
/// decoding result as decoding `suffix` directly.
proof fn lemma_decode_from_shift(
    prefix: Seq<u8>,
    suffix: Seq<u8>,
    k: nat,
    out: Seq<u8>,
    max_output: nat,
)
    requires
        k <= suffix.len(),
    ensures
        decode_from(prefix + suffix, prefix.len() + k, out, max_output)
            == decode_from(suffix, k, out, max_output),
    decreases suffix.len() - k,
{
    let full = prefix + suffix;
    assert(full.len() == prefix.len() + suffix.len());
    if k >= suffix.len() {
        assert(prefix.len() + k >= full.len());
    } else {
        let p = prefix.len() + k;
        assert(full[p as int] == suffix[k as int]);
        let tag = suffix[k as int];
        if tag < 0x80u8 {
            let literal_len: nat = (tag as nat) + 1;
            if out.len() + literal_len <= max_output && k + 1 + literal_len <= suffix.len() {
                assert(full.subrange((p + 1) as int, (p + 1 + literal_len) as int)
                    =~= suffix.subrange((k + 1) as int, (k + 1 + literal_len) as int));
                lemma_decode_from_shift(
                    prefix,
                    suffix,
                    k + 1 + literal_len,
                    out + suffix.subrange((k + 1) as int, (k + 1 + literal_len) as int),
                    max_output,
                );
            }
        } else {
            let match_len: nat = ((tag & 0x7Fu8) as nat) + (MIN_MATCH_LEN as nat);
            if k + 1 < suffix.len() {
                assert(full[(p + 1) as int] == suffix[(k + 1) as int]);
                let dist_byte = suffix[(k + 1) as int];
                let distance: nat = (dist_byte as nat) + 1;
                if distance <= out.len() && out.len() + match_len <= max_output {
                    lemma_decode_from_shift(
                        prefix,
                        suffix,
                        k + 2,
                        spec_copy_back(out, distance, match_len),
                        max_output,
                    );
                }
            }
        }
    }
}

/// Compositional stream-concatenation law for `decode_from`:
/// If `prefix` cleanly decodes from `(pos, out)` to `Ok(mid)`, then `prefix + suffix`
/// decodes to whatever `suffix` decodes starting from `mid`.
pub proof fn lemma_decode_from_concat(
    prefix: Seq<u8>,
    suffix: Seq<u8>,
    pos: nat,
    out: Seq<u8>,
    mid: Seq<u8>,
    max_output: nat,
)
    requires
        pos <= prefix.len(),
        decode_from(prefix, pos, out, max_output) == Ok(mid),
    ensures
        decode_from(prefix + suffix, pos, out, max_output)
            == decode_from(suffix, 0, mid, max_output),
    decreases prefix.len() - pos,
{
    let full = prefix + suffix;
    if pos >= prefix.len() {
        assert(pos == prefix.len());
        assert(out == mid);
        lemma_decode_from_shift(prefix, suffix, 0, out, max_output);
    } else {
        assert(full[pos as int] == prefix[pos as int]);
        let tag = prefix[pos as int];
        if tag < 0x80u8 {
            let literal_len: nat = (tag as nat) + 1;
            assert(out.len() + literal_len <= max_output);
            assert(pos + 1 + literal_len <= prefix.len());
            let lits = prefix.subrange((pos + 1) as int, (pos + 1 + literal_len) as int);
            assert(full.subrange((pos + 1) as int, (pos + 1 + literal_len) as int) =~= lits);
            lemma_decode_from_concat(
                prefix,
                suffix,
                pos + 1 + literal_len,
                out + lits,
                mid,
                max_output,
            );
        } else {
            let match_len: nat = ((tag & 0x7Fu8) as nat) + (MIN_MATCH_LEN as nat);
            assert(pos + 1 < prefix.len());
            assert(full[(pos + 1) as int] == prefix[(pos + 1) as int]);
            let dist_byte = prefix[(pos + 1) as int];
            let distance: nat = (dist_byte as nat) + 1;
            assert(distance <= out.len());
            assert(out.len() + match_len <= max_output);
            lemma_decode_from_concat(
                prefix,
                suffix,
                pos + 2,
                spec_copy_back(out, distance, match_len),
                mid,
                max_output,
            );
        }
    }
}

/// Appending a single valid literal-run token preserves the `decode_spec` invariant.
pub proof fn lemma_decode_spec_append_literal(
    prefix: Seq<u8>,
    mid: Seq<u8>,
    chunk: Seq<u8>,
    tag: u8,
    max_output: nat,
)
    requires
        decode_spec(prefix, max_output) == Ok(mid),
        1 <= chunk.len() <= MAX_LITERAL_RUN,
        tag as nat == chunk.len() - 1,
        mid.len() + chunk.len() <= max_output,
    ensures
        decode_spec(prefix + seq![tag] + chunk, max_output) == Ok(mid + chunk),
{
    let token = seq![tag] + chunk;
    assert(prefix + seq![tag] + chunk =~= prefix + token);
    lemma_decode_from_concat(prefix, token, 0, Seq::empty(), mid, max_output);
    assert(token[0] == tag);
    assert(tag < 0x80u8);
    assert((tag as nat) + 1 == chunk.len());
    assert(token.len() == 1 + chunk.len());
    assert(token.subrange(1, (1 + chunk.len()) as int) =~= chunk);
    assert(decode_from(token, 0, mid, max_output)
        == decode_from(token, token.len(), mid + chunk, max_output));
    assert(decode_from(token, token.len(), mid + chunk, max_output) == Ok(mid + chunk));
}

/// Appending a single valid 2-byte match token preserves the `decode_spec` invariant.
pub proof fn lemma_decode_spec_append_match(
    prefix: Seq<u8>,
    mid: Seq<u8>,
    distance: nat,
    match_len: nat,
    tag: u8,
    dist_byte: u8,
    max_output: nat,
)
    requires
        decode_spec(prefix, max_output) == Ok(mid),
        1 <= distance <= MAX_DISTANCE,
        distance <= mid.len(),
        MIN_MATCH_LEN <= match_len <= MAX_MATCH_LEN,
        tag == (0x80u8 | ((match_len - MIN_MATCH_LEN) as u8)),
        dist_byte == (distance - 1) as u8,
        mid.len() + match_len <= max_output,
    ensures
        decode_spec(prefix + seq![tag, dist_byte], max_output)
            == Ok(spec_copy_back(mid, distance, match_len)),
{
    let token = seq![tag, dist_byte];
    lemma_decode_from_concat(prefix, token, 0, Seq::empty(), mid, max_output);
    assert(token[0] == tag);
    assert(token[1] == dist_byte);
    let code: u8 = (match_len - MIN_MATCH_LEN) as u8;
    assert(code < 128u8);
    assert(tag >= 0x80u8 && (tag & 0x7Fu8) == code) by (bit_vector)
        requires
            tag == (0x80u8 | code),
            code < 128u8;
    assert((dist_byte as nat) + 1 == distance);
    let next_out = spec_copy_back(mid, distance, match_len);
    assert(decode_from(token, 0, mid, max_output) == decode_from(token, 2, next_out, max_output));
    assert(decode_from(token, 2, next_out, max_output) == Ok(next_out));
}

/// If `input[pos + m] == input[pos - distance + m]` for all `0 <= m < matched`, then
/// `spec_copy_back(input[..pos], distance, matched)` equals `input[..pos + matched]`.
pub proof fn lemma_match_equals_copy_back(
    input: Seq<u8>,
    pos: nat,
    distance: nat,
    matched: nat,
)
    requires
        1 <= distance <= pos,
        pos + matched <= input.len(),
        forall|m: int| 0 <= m < matched ==> input[(pos - distance + m) as int] == #[trigger] input[(pos + m) as int],
    ensures
        spec_copy_back(input.subrange(0, pos as int), distance, matched)
            =~= input.subrange(0, (pos + matched) as int),
    decreases matched,
{
    if matched == 0 {
        assert(pos + 0 == pos);
    } else {
        let prev_m = (matched - 1) as nat;
        lemma_match_equals_copy_back(input, pos, distance, prev_m);
        let prev = spec_copy_back(input.subrange(0, pos as int), distance, prev_m);
        assert(prev =~= input.subrange(0, (pos + prev_m) as int));
        assert(prev.len() == pos + prev_m);
        let src_byte = prev[(prev.len() - distance) as int];
        assert(src_byte == input[(pos - distance + prev_m) as int]);
        assert(input[(pos - distance + prev_m) as int] == input[(pos + prev_m) as int]);
        assert(prev.push(src_byte) =~= input.subrange(0, (pos + matched) as int));
    }
}

/// Converts a verified value in `0..=255` to `u8` with zero `as` casts
/// (satisfies `cast_possible_truncation = "forbid"` and lowers to a single byte move in `--release`).
fn usize_to_u8_checked(val: usize) -> (b: u8)
    requires
        val <= 255,
    ensures
        b as nat == val as nat,
{
    let mut b: u8 = 0;
    let mut rem: usize = val;
    if rem >= 128 {
        b += 128;
        rem -= 128;
    }
    if rem >= 64 {
        b += 64;
        rem -= 64;
    }
    if rem >= 32 {
        b += 32;
        rem -= 32;
    }
    if rem >= 16 {
        b += 16;
        rem -= 16;
    }
    if rem >= 8 {
        b += 8;
        rem -= 8;
    }
    if rem >= 4 {
        b += 4;
        rem -= 4;
    }
    if rem >= 2 {
        b += 2;
        rem -= 2;
    }
    if rem >= 1 {
        b += 1;
    }
    assert(rem <= 1);
    b
}

/// Untrusted match-finding heuristic (zero functional correctness obligation).
struct HashWindowHeuristic {
    head: Vec<usize>,
}

impl HashWindowHeuristic {
    fn new() -> (s: Self)
        ensures
            s.head@.len() == HASH_TABLE_SIZE,
    {
        let mut head: Vec<usize> = Vec::with_capacity(HASH_TABLE_SIZE);
        let mut i: usize = 0;
        while i < HASH_TABLE_SIZE
            invariant
                0 <= i <= HASH_TABLE_SIZE,
                head@.len() == i,
            decreases HASH_TABLE_SIZE - i,
        {
            head.push(0);
            i += 1;
        }
        HashWindowHeuristic { head }
    }

    fn hash3(b0: u8, b1: u8, b2: u8) -> (slot: usize)
        ensures
            slot < HASH_TABLE_SIZE,
    {
        let mixed: u32 = u32::from(b0)
            .wrapping_mul(0x1E35_A7BDu32)
            .wrapping_add(u32::from(b1).wrapping_mul(0x9E37_79B1u32))
            .wrapping_add(u32::from(b2).wrapping_mul(0x85EB_CA77u32));
        let top: u8 = ((mixed >> 24) & 0xFFu32) as u8;
        usize::from(top)
    }

    /// Proposes a candidate `(distance, max_len)` match at `pos` and records `pos`.
    fn propose_and_record(&mut self, input: &[u8], pos: usize) -> (prop: Option<(usize, usize)>)
        requires
            old(self).head@.len() == HASH_TABLE_SIZE,
            pos < input@.len(),
        ensures
            final(self).head@.len() == HASH_TABLE_SIZE,
    {
        if input.len() - pos < MIN_MATCH_LEN {
            return None;
        }
        let b0 = input[pos];
        let b1 = input[pos + 1];
        let b2 = input[pos + 2];
        let slot_idx = Self::hash3(b0, b1, b2);
        let prev_plus_one = self.head[slot_idx];
        // Note: `pos < input.len() <= isize::MAX < usize::MAX`, so `pos + 1` never overflows.
        self.head.set(slot_idx, pos + 1);

        if prev_plus_one == 0 {
            return None;
        }
        let prev_pos = prev_plus_one - 1;
        if prev_pos >= pos {
            return None;
        }
        let distance = pos - prev_pos;
        if distance == 0 || distance > MAX_DISTANCE {
            return None;
        }
        let remaining = input.len() - pos;
        let max_len = if remaining < MAX_MATCH_LEN {
            remaining
        } else {
            MAX_MATCH_LEN
        };
        Some((distance, max_len))
    }
}

/// Narrow verified emitter: the ONLY component allowed to write encoded tokens.
struct ValidatedEmitter<'a> {
    input: &'a [u8],
    pos: usize,
    pending_start: usize,
    out: Vec<u8>,
}

impl<'a> ValidatedEmitter<'a> {
    spec fn inv(&self) -> bool {
        &&& self.pending_start <= self.pos <= self.input@.len()
        &&& decode_spec(self.out@, self.input@.len())
            == Ok(self.input@.subrange(0, self.pending_start as int))
        &&& self.out@.len() <= 2 * self.pending_start
        &&& (self.pending_start == 0 <==> self.out@.len() == 0)
    }

    fn new(input: &'a [u8]) -> (e: Self)
        ensures
            e.inv(),
            e.input@ == input@,
            e.pos == 0,
            e.pending_start == 0,
    {
        let out: Vec<u8> = Vec::with_capacity(input.len());
        assert(input@.subrange(0, 0) =~= Seq::<u8>::empty());
        ValidatedEmitter {
            input,
            pos: 0,
            pending_start: 0,
            out,
        }
    }

    /// Flushes all pending literal bytes in chunks of `1..=MAX_LITERAL_RUN`.
    fn flush_literals(&mut self)
        requires
            old(self).inv(),
        ensures
            final(self).inv(),
            final(self).input@ == old(self).input@,
            final(self).pos == old(self).pos,
            final(self).pending_start == final(self).pos,
    {
        while self.pending_start < self.pos
            invariant
                self.inv(),
                self.input@ == old(self).input@,
                self.pos == old(self).pos,
            decreases self.pos - self.pending_start,
        {
            let rem = self.pos - self.pending_start;
            let chunk_len: usize = if rem < MAX_LITERAL_RUN {
                rem
            } else {
                MAX_LITERAL_RUN
            };
            let tag: u8 = usize_to_u8_checked(chunk_len - 1);
            let start: usize = self.pending_start;
            let ghost prefix = self.out@;
            let ghost mid = self.input@.subrange(0, start as int);
            let ghost chunk = self.input@.subrange(start as int, (start + chunk_len) as int);

            self.out.push(tag);
            let ghost after_tag = self.out@;
            assert(after_tag =~= prefix + seq![tag]);

            let mut k: usize = 0;
            while k < chunk_len
                invariant
                    0 <= k <= chunk_len,
                    start == self.pending_start,
                    start + chunk_len <= self.pos <= self.input@.len(),
                    after_tag =~= prefix + seq![tag],
                    self.out@ =~= after_tag + self.input@.subrange(start as int, (start + k) as int),
                decreases chunk_len - k,
            {
                let b = self.input[start + k];
                self.out.push(b);
                assert(self.input@.subrange(start as int, (start + k + 1) as int)
                    =~= self.input@.subrange(start as int, (start + k) as int).push(b));
                k += 1;
            }

            proof {
                assert(self.out@ =~= prefix + seq![tag] + chunk);
                assert(mid + chunk =~= self.input@.subrange(0, (start + chunk_len) as int));
                lemma_decode_spec_append_literal(
                    prefix,
                    mid,
                    chunk,
                    tag,
                    self.input@.len(),
                );
            }
            self.pending_start += chunk_len;
        }
    }

    fn emit_literal(&mut self)
        requires
            old(self).inv(),
            old(self).pos < old(self).input@.len(),
        ensures
            final(self).inv(),
            final(self).input@ == old(self).input@,
            final(self).pos == old(self).pos + 1,
    {
        let _input_len: usize = self.input.len();
        assert(self.pos < _input_len);
        self.pos += 1;
    }

    /// Validates an untrusted `(distance, max_len)` match proposal against ground-truth input.
    fn try_emit_match(&mut self, distance: usize, max_len: usize) -> (emitted: Option<usize>)
        requires
            old(self).inv(),
            old(self).pos < old(self).input@.len(),
        ensures
            final(self).inv(),
            final(self).input@ == old(self).input@,
            match emitted {
                Some(m) => m >= MIN_MATCH_LEN && final(self).pos == old(self).pos + m,
                None => final(self).pos == old(self).pos,
            },
    {
        if distance == 0 || distance > MAX_DISTANCE || distance > self.pos {
            return None;
        }
        let rem = self.input.len() - self.pos;
        let limit0 = if max_len < MAX_MATCH_LEN {
            max_len
        } else {
            MAX_MATCH_LEN
        };
        let limit = if limit0 < rem { limit0 } else { rem };
        if limit < MIN_MATCH_LEN {
            return None;
        }

        let src_start = self.pos - distance;
        let mut matched: usize = 0;
        while matched < limit
            invariant
                0 <= matched <= limit,
                limit <= MAX_MATCH_LEN,
                1 <= distance <= self.pos,
                src_start == self.pos - distance,
                src_start < self.pos,
                self.pos + limit <= self.input@.len(),
                self.input@.len() <= usize::MAX,
                forall|m: int| 0 <= m < matched
                    ==> self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int],
            decreases limit - matched,
        {
            if self.input[src_start + matched] != self.input[self.pos + matched] {
                break;
            }
            matched += 1;
        }

        if matched < MIN_MATCH_LEN {
            return None;
        }

        self.flush_literals();

        let len_code: u8 = usize_to_u8_checked(matched - MIN_MATCH_LEN);
        let tag: u8 = 0x80u8 | len_code;
        let dist_code: u8 = usize_to_u8_checked(distance - 1);

        let ghost prefix = self.out@;
        let ghost mid = self.input@.subrange(0, self.pos as int);
        self.out.push(tag);
        self.out.push(dist_code);

        proof {
            assert(self.out@ =~= prefix + seq![tag, dist_code]);
            lemma_decode_spec_append_match(
                prefix,
                mid,
                distance as nat,
                matched as nat,
                tag,
                dist_code,
                self.input@.len(),
            );
            lemma_match_equals_copy_back(
                self.input@,
                self.pos as nat,
                distance as nat,
                matched as nat,
            );
        }

        self.pos += matched;
        self.pending_start = self.pos;
        Some(matched)
    }

    fn finish(mut self) -> (out: Vec<u8>)
        requires
            self.inv(),
            self.pos == self.input@.len(),
        ensures
            decode_spec(out@, self.input@.len()) == Ok(self.input@),
            out@.len() <= 2 * self.input@.len(),
            out@.len() == 0 <==> self.input@.len() == 0,
    {
        self.flush_literals();
        assert(self.input@.subrange(0, self.input@.len() as int) =~= self.input@);
        self.out
    }
}

/// Unbounded Verus-proved encoder for the wire format in [`crate::spec_codec`].
///
/// Proves for **every** byte slice `input` of arbitrary length:
/// 1. `decode_spec(out@, input@.len()) == Ok(input@)` (exact lossless reconstruction).
/// 2. `out@.len() <= 2 * input@.len()` and `out@.is_empty() <==> input@.is_empty()`.
/// 3. Zero panics, zero arithmetic overflow, zero OOB indexing, zero `unsafe`.
pub fn encode_verified(input: &[u8]) -> (out: Vec<u8>)
    ensures
        decode_spec(out@, input@.len()) == Ok(input@),
        out@.len() <= 2 * input@.len(),
        out@.len() == 0 <==> input@.len() == 0,
{
    let mut heuristic = HashWindowHeuristic::new();
    let mut emitter = ValidatedEmitter::new(input);

    while emitter.pos < input.len()
        invariant
            heuristic.head@.len() == HASH_TABLE_SIZE,
            emitter.inv(),
            emitter.input@ == input@,
        decreases input@.len() - emitter.pos,
    {
        let cur_pos = emitter.pos;
        let prop = heuristic.propose_and_record(input, cur_pos);
        let emitted = match prop {
            Some((dist, max_len)) => emitter.try_emit_match(dist, max_len),
            None => None,
        };

        if let Some(_matched_len) = emitted {
            if cur_pos + 1 < emitter.pos {
                let _: Option<(usize, usize)> = heuristic.propose_and_record(input, cur_pos + 1);
            }
        } else {
            emitter.emit_literal();
        }
    }

    emitter.finish()
}

/// Composed end-to-end round-trip theorem (mirroring `rattle/examples/zlib/round_trip`):
/// follows purely from the verified contracts of [`encode_verified`] and [`decode_verified`].
pub fn round_trip_verified(input: &[u8]) -> (res: Result<Vec<u8>, DecodeError>)
    ensures
        spec_result_view(res) == Ok(input@),
{
    let encoded = encode_verified(input);
    decode_verified(encoded.as_slice(), input.len())
}

} // verus!
