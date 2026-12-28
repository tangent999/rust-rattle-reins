//! Unbounded Verus-proved encoder (`encode_verified`) and round-trip theorem
//! (`round_trip_verified`).
//!
//! Mirrors `anthropics/rattle/examples/zlib/blocks`:
//! - **Untrusted Heuristic (`HashWindowHeuristic`)**: proposes candidate back-reference
//!   positions using a stack-allocated 256-entry hash table with **zero functional
//!   correctness obligation**.
//! - **Narrow Verified Emitter (`ValidatedEmitter`)**: verifies every candidate match
//!   using 8-byte `u64` word comparison (`u64_from_le_bytes` + `trailing_zeros`),
//!   flushes literals via bulk `Vec::extend_from_slice` (`memcpy`), and maintains
//!   the ghost invariant that `decode_spec(out@)` always reconstructs
//!   `input@[0..pending_start]` within `2 * pending_start` bytes.

use reins_proved_ops::{
    ProvedBuf, array_get_unchecked, array_set_unchecked, proved_u32_to_usize, proved_usize_to_u8,
    slice_get_unchecked, slice_read_u32_le_unchecked, slice_read_u64_le_unchecked,
};
use vstd::prelude::*;
use vstd::slice::slice_subrange;

use crate::decode_kernel::{decode_verified, decode_zero_check};
use crate::spec_codec::{DecodeError, MAX_DISTANCE, MAX_LITERAL_RUN, MAX_MATCH_LEN, MIN_MATCH_LEN};
#[cfg(verus_only)]
use crate::spec_codec::{decode_from, decode_spec, spec_copy_back, spec_result_view};
#[cfg(verus_only)]
use vstd::bytes::{
    lemma_auto_spec_u64_to_from_le_bytes, spec_u64_from_le_bytes, spec_u64_to_le_bytes,
    spec_u64_to_le_bytes_open, spec_u64_to_le_bytes_to_open,
};
#[cfg(verus_only)]
use vstd::std_specs::bits::{axiom_u64_trailing_zeros, u64_trailing_zeros};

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

/// Two 8-byte slices whose little-endian `u64` words XOR to `0` are byte-for-byte identical.
proof fn lemma_u64_le_eq_bytes(s1: Seq<u8>, s2: Seq<u8>)
    requires
        s1.len() == 8,
        s2.len() == 8,
        (spec_u64_from_le_bytes(s1) ^ spec_u64_from_le_bytes(s2)) == 0u64,
    ensures
        forall|j: int| 0 <= j < 8 ==> s1[j] == s2[j],
{
    let a = spec_u64_from_le_bytes(s1);
    let b = spec_u64_from_le_bytes(s2);
    assert(a == b) by (bit_vector)
        requires (a ^ b) == 0u64;
    lemma_auto_spec_u64_to_from_le_bytes();
    assert(spec_u64_to_le_bytes(a) == s1);
    assert(spec_u64_to_le_bytes(b) == s2);
}

/// If `diff = a ^ b != 0`, every leading byte strictly before `diff.trailing_zeros() / 8`
/// is identical between the two 8-byte slices.
proof fn lemma_u64_le_xor_prefix_eq(s1: Seq<u8>, s2: Seq<u8>)
    requires
        s1.len() == 8,
        s2.len() == 8,
        (spec_u64_from_le_bytes(s1) ^ spec_u64_from_le_bytes(s2)) != 0u64,
    ensures
        ({
            let diff = spec_u64_from_le_bytes(s1) ^ spec_u64_from_le_bytes(s2);
            let k = (u64_trailing_zeros(diff) / 8) as int;
            0 <= k < 8 && (forall|j: int| 0 <= j < k ==> s1[j] == s2[j])
        }),
{
    let a = spec_u64_from_le_bytes(s1);
    let b = spec_u64_from_le_bytes(s2);
    let diff = a ^ b;
    axiom_u64_trailing_zeros(diff);
    let tz: u64 = u64_trailing_zeros(diff) as u64;
    assert(tz < 64u64);
    assert((diff << sub(64u64, tz)) == 0u64);

    lemma_auto_spec_u64_to_from_le_bytes();
    spec_u64_to_le_bytes_to_open(a);
    spec_u64_to_le_bytes_to_open(b);
    assert(s1 == spec_u64_to_le_bytes_open(a));
    assert(s2 == spec_u64_to_le_bytes_open(b));

    let k: u64 = tz / 8u64;
    assert(
        (0u64 < k ==> ((a & 0xffu64) == (b & 0xffu64)))
        && (1u64 < k ==> (((a >> 8u64) & 0xffu64) == ((b >> 8u64) & 0xffu64)))
        && (2u64 < k ==> (((a >> 16u64) & 0xffu64) == ((b >> 16u64) & 0xffu64)))
        && (3u64 < k ==> (((a >> 24u64) & 0xffu64) == ((b >> 24u64) & 0xffu64)))
        && (4u64 < k ==> (((a >> 32u64) & 0xffu64) == ((b >> 32u64) & 0xffu64)))
        && (5u64 < k ==> (((a >> 40u64) & 0xffu64) == ((b >> 40u64) & 0xffu64)))
        && (6u64 < k ==> (((a >> 48u64) & 0xffu64) == ((b >> 48u64) & 0xffu64)))
    ) by (bit_vector)
        requires
            diff == (a ^ b),
            tz < 64u64,
            k == tz / 8u64,
            (diff << sub(64u64, tz)) == 0u64;

    assert forall|j: int| 0 <= j < (k as int) implies s1[j] == s2[j] by {
        if j == 0 {
            assert(s1[0] == (a & 0xffu64) as u8 && s2[0] == (b & 0xffu64) as u8);
        } else if j == 1 {
            assert(s1[1] == ((a >> 8u64) & 0xffu64) as u8 && s2[1] == ((b >> 8u64) & 0xffu64) as u8);
        } else if j == 2 {
            assert(s1[2] == ((a >> 16u64) & 0xffu64) as u8 && s2[2] == ((b >> 16u64) & 0xffu64) as u8);
        } else if j == 3 {
            assert(s1[3] == ((a >> 24u64) & 0xffu64) as u8 && s2[3] == ((b >> 24u64) & 0xffu64) as u8);
        } else if j == 4 {
            assert(s1[4] == ((a >> 32u64) & 0xffu64) as u8 && s2[4] == ((b >> 32u64) & 0xffu64) as u8);
        } else if j == 5 {
            assert(s1[5] == ((a >> 40u64) & 0xffu64) as u8 && s2[5] == ((b >> 40u64) & 0xffu64) as u8);
        } else {
            assert(j == 6);
            assert(s1[6] == ((a >> 48u64) & 0xffu64) as u8 && s2[6] == ((b >> 48u64) & 0xffu64) as u8);
        }
    };
}

/// Reads an 8-byte little-endian `u64` directly from `input[offset..offset + 8]`.
///
/// Slicing to an exact 8-byte subslice first (`s.len() == 8`) lets LLVM eliminate
/// all 8 element bounds checks and fold `u64::from_le_bytes` into a single
/// unaligned 64-bit load even without cross-crate LTO.
#[inline(always)]
fn read_u64_le(input: &[u8], offset: usize) -> (val: u64)
    requires
        offset + 8 <= input@.len(),
        input@.len() <= usize::MAX,
    ensures
        val == spec_u64_from_le_bytes(input@.subrange(offset as int, (offset + 8) as int)),
{
    let s = slice_subrange(input, offset, offset + 8);
    let arr: [u8; 8] = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]];
    proof {
        assert(arr@ =~= s@);
    }
    u64::from_le_bytes(arr)
}

/// Converts a verified value in `0..=255` to `u8` via `u8::try_from` (zero `as` casts;
/// Verus proves the `Err` branch unreachable, lowering to a single byte move in `--release`).
#[inline]
fn usize_to_u8_checked(val: usize) -> (b: u8)
    requires
        val <= 255,
    ensures
        b as nat == val as nat,
{
    match u8::try_from(val) {
        Ok(b) => b,
        Err(_) => {
            assert(false);
            0u8
        }
    }
}

/// Converts a verified value in `0..=7` (`u32`) to `usize` with zero `as` casts.
#[inline]
fn small_u32_to_usize(val: u32) -> (r: usize)
    requires
        val < 8,
    ensures
        r as nat == val as nat,
{
    match u8::try_from(val) {
        Ok(b) => usize::from(b),
        Err(_) => {
            assert(false);
            0usize
        }
    }
}

/// Untrusted match-finding heuristic (zero functional correctness obligation).
///
/// Uses a stack-allocated 256-entry table (`2 KiB`) with zero heap allocation.
struct HashWindowHeuristic {
    head: [usize; HASH_TABLE_SIZE],
}

impl HashWindowHeuristic {
    #[inline]
    fn new() -> (s: Self) {
        HashWindowHeuristic {
            head: [0usize; HASH_TABLE_SIZE],
        }
    }

    #[inline]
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
    #[inline]
    fn propose_and_record(&mut self, input: &[u8], pos: usize) -> (prop: Option<(usize, usize)>)
        requires
            pos < input@.len(),
    {
        if input.len() - pos < MIN_MATCH_LEN {
            return None;
        }
        let b0 = input[pos];
        let b1 = input[pos + 1];
        let b2 = input[pos + 2];
        let slot_idx = Self::hash3(b0, b1, b2);
        let prev_plus_one = self.head[slot_idx];
        // `pos < input.len() <= isize::MAX < usize::MAX`, so `pos + 1` never overflows.
        self.head[slot_idx] = pos + 1;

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

    /// Flushes all pending literal bytes in chunks of `1..=MAX_LITERAL_RUN`
    /// using bulk `Vec::extend_from_slice` (`memcpy`).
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

            let chunk_slice = slice_subrange(self.input, start, start + chunk_len);
            self.out.extend_from_slice(chunk_slice);

            proof {
                assert(chunk_slice@ =~= chunk);
                assert forall|i: int| 0 <= i < self.out@.len() implies #[trigger]
                    self.out@[i] == (after_tag + chunk)[i]
                by {
                    if i >= after_tag.len() {
                        assert(cloned::<u8>(chunk[i - after_tag.len()], self.out@[i]));
                    }
                };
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

    #[inline]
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

    /// Validates an untrusted `(distance, max_len)` match proposal against ground-truth input
    /// using 8-byte `u64` word comparison (`u64_from_le_bytes` + `trailing_zeros`).
    #[inline]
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
        let mut diverged = false;

        // Fast 8-byte word comparison loop (works for both non-overlapping and overlapping RLE
        // matches because `self.input` is immutable).
        while matched + 8 <= limit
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
            let a = read_u64_le(self.input, src_start + matched);
            let b = read_u64_le(self.input, self.pos + matched);
            let ghost s1 = self.input@.subrange((src_start + matched) as int, (src_start + matched + 8) as int);
            let ghost s2 = self.input@.subrange((self.pos + matched) as int, (self.pos + matched + 8) as int);
            let diff = a ^ b;
            if diff == 0 {
                proof {
                    lemma_u64_le_eq_bytes(s1, s2);
                    assert forall|m: int| 0 <= m < matched + 8
                        implies self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int]
                    by {
                        if m >= matched {
                            let j = m - matched;
                            assert(s1[j] == self.input@[(src_start + m) as int]);
                            assert(s2[j] == self.input@[(self.pos + m) as int]);
                        }
                    };
                }
                matched += 8;
            } else {
                let tz: u32 = diff.trailing_zeros();
                proof {
                    lemma_u64_le_xor_prefix_eq(s1, s2);
                }
                let eq_bytes: usize = small_u32_to_usize(tz / 8);
                proof {
                    assert forall|m: int| 0 <= m < matched + eq_bytes
                        implies self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int]
                    by {
                        if m >= matched {
                            let j = m - matched;
                            assert(s1[j] == self.input@[(src_start + m) as int]);
                            assert(s2[j] == self.input@[(self.pos + m) as int]);
                        }
                    };
                }
                matched += eq_bytes;
                diverged = true;
                break;
            }
        }

        if !diverged {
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

// ==============================================================================
// L3+ Proved Zero-Check Encoder (`encode_zero_check`) & Round-Trip Theorem
// ==============================================================================

impl HashWindowHeuristic {
    /// Record a candidate even when its three-byte key rejects a collision.
    /// The emitter still validates the full match before writing anything.
    #[inline(always)]
    fn propose_and_record_zero_check(
        &mut self,
        keys: &mut [u32; HASH_TABLE_SIZE],
        input: &[u8],
        pos: usize,
    ) -> (prop: Option<(usize, usize)>)
        requires
            pos < input@.len(),
    {
        let remaining = input.len() - pos;
        if remaining < MIN_MATCH_LEN {
            return None;
        }
        let (slot_idx, key) = if remaining >= 4 {
            let word = slice_read_u32_le_unchecked(input, pos);
            let prefix = word & 0x00FF_FFFFu32;
            let mixed: u32 = prefix.wrapping_mul(0x1E35_A7BDu32);
            let top: u8 = ((mixed >> 24) & 0xFFu32) as u8;
            (usize::from(top), prefix)
        } else {
            let b0 = *slice_get_unchecked(input, pos);
            let b1 = *slice_get_unchecked(input, pos + 1);
            let b2 = *slice_get_unchecked(input, pos + 2);
            (Self::hash3(b0, b1, b2), 0u32)
        };

        let prev_plus_one = *array_get_unchecked(&self.head, slot_idx);
        array_set_unchecked(&mut self.head, slot_idx, pos + 1);

        // A match needs at least three equal bytes. The last three bytes
        // use hash3 and bypass the key cache (no fourth byte to read).
        if remaining >= 4 {
            let previous_key = keys[slot_idx];
            keys[slot_idx] = key;
            if previous_key != key {
                return None;
            }
        }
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
        let max_len = if remaining < MAX_MATCH_LEN {
            remaining
        } else {
            MAX_MATCH_LEN
        };
        Some((distance, max_len))
    }
}

/// Preallocated verified emitter backed by [`ProvedBuf<u8>`].
///
/// Proves the tight capacity invariant `out@.len() <= pending_start + pending_start / 128`
/// so a single pre-allocation of `input.len() + input.len() / 128 + 1` bytes
/// is sufficient for the entire encode pass. Public buffer guards remain active.
struct ZeroCheckEmitter<'a> {
    input: &'a [u8],
    pos: usize,
    pending_start: usize,
    out: ProvedBuf<u8>,
}

impl<'a> ZeroCheckEmitter<'a> {
    spec fn inv(&self) -> bool {
        &&& self.pending_start <= self.pos <= self.input@.len()
        &&& self.input@.len() <= usize::MAX / 2
        &&& decode_spec(self.out@, self.input@.len())
            == Ok(self.input@.subrange(0, self.pending_start as int))
        &&& self.out@.len() <= self.pending_start + self.pending_start / 128
        &&& (self.pending_start == 0 <==> self.out@.len() == 0)
        &&& self.out.spec_cap() >= self.input@.len() + self.input@.len() / 128 + 1
    }

    fn new(input: &'a [u8]) -> (e: Self)
        requires
            input@.len() <= usize::MAX / 2,
        ensures
            e.inv(),
            e.input@ == input@,
            e.pos == 0,
            e.pending_start == 0,
    {
        let max_cap: usize = input.len() + input.len() / 128 + 1;
        let out: ProvedBuf<u8> = ProvedBuf::with_capacity(max_cap);
        assert(input@.subrange(0, 0) =~= Seq::<u8>::empty());
        ZeroCheckEmitter {
            input,
            pos: 0,
            pending_start: 0,
            out,
        }
    }

    /// Flushes all pending literal bytes into pre-reserved `ProvedBuf<u8>` spare
    /// capacity with zero bounds checks and zero capacity checks.
    #[inline(always)]
    fn flush_literals(&mut self)
        requires
            old(self).inv(),
        ensures
            final(self).input@ == old(self).input@,
            final(self).pos == old(self).pos,
            final(self).pending_start == final(self).pos,
            final(self).input@.len() <= usize::MAX / 2,
            decode_spec(final(self).out@, final(self).input@.len())
                == Ok(final(self).input@.subrange(0, final(self).pos as int)),
            final(self).out@.len() <= final(self).pos + final(self).pos / 128 + 1,
            (final(self).pos == 0 <==> final(self).out@.len() == 0),
            final(self).out.spec_cap() >= final(self).input@.len() + final(self).input@.len() / 128 + 1,
    {
        while self.pos - self.pending_start >= MAX_LITERAL_RUN
            invariant
                self.inv(),
                self.input@ == old(self).input@,
                self.pos == old(self).pos,
            decreases self.pos - self.pending_start,
        {
            let start: usize = self.pending_start;
            let tag: u8 = 127u8;
            let ghost prefix = self.out@;
            let ghost mid = self.input@.subrange(0, start as int);
            let ghost chunk = self.input@.subrange(start as int, (start + MAX_LITERAL_RUN) as int);

            self.out
                .extend_tag_and_subslice_unchecked(tag, self.input, start, MAX_LITERAL_RUN);

            proof {
                assert(mid + chunk =~= self.input@.subrange(0, (start + MAX_LITERAL_RUN) as int));
                lemma_decode_spec_append_literal(
                    prefix,
                    mid,
                    chunk,
                    tag,
                    self.input@.len(),
                );
            }
            self.pending_start = start + MAX_LITERAL_RUN;
        }

        if self.pending_start < self.pos {
            let start: usize = self.pending_start;
            let chunk_len: usize = self.pos - start;
            let tag: u8 = proved_usize_to_u8(chunk_len - 1);
            let ghost prefix = self.out@;
            let ghost mid = self.input@.subrange(0, start as int);
            let ghost chunk = self.input@.subrange(start as int, (start + chunk_len) as int);

            self.out
                .extend_tag_and_subslice_unchecked(tag, self.input, start, chunk_len);

            proof {
                assert(mid + chunk =~= self.input@.subrange(0, (start + chunk_len) as int));
                lemma_decode_spec_append_literal(
                    prefix,
                    mid,
                    chunk,
                    tag,
                    self.input@.len(),
                );
            }
            self.pending_start = self.pos;
        }
    }

    #[inline(always)]
    fn emit_literal(&mut self)
        requires
            old(self).inv(),
            old(self).pos < old(self).input@.len(),
        ensures
            final(self).inv(),
            final(self).input@ == old(self).input@,
            final(self).pos == old(self).pos + 1,
    {
        self.pos += 1;
    }

    /// Validates an untrusted `(distance, max_len)` match proposal using
    /// single-instruction unaligned 64-bit loads (`slice_read_u64_le_unchecked`),
    /// zero-bounds-check tail bytes, and zero-capacity-check token emission.
    #[inline(always)]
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
        // Bound both windows once. Distance can be shorter than the match,
        // so the two read-only windows may overlap.
        let prior = slice_subrange(self.input, src_start, src_start + limit);
        let current = slice_subrange(self.input, self.pos, self.pos + limit);
        let mut matched: usize = 0;
        let mut diverged = false;

        // Compare whole words, then handle at most seven trailing bytes.
        while matched + 8 <= limit
            invariant
                0 <= matched <= limit,
                prior@ == self.input@.subrange(src_start as int, (src_start + limit) as int),
                current@ == self.input@.subrange(self.pos as int, (self.pos + limit) as int),
                limit <= MAX_MATCH_LEN,
                1 <= distance <= self.pos,
                src_start == self.pos - distance,
                src_start < self.pos,
                self.pos + limit <= self.input@.len(),
                self.input@.len() <= usize::MAX / 2,
                forall|m: int| 0 <= m < matched
                    ==> self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int],
            decreases limit - matched,
        {
            let a = slice_read_u64_le_unchecked(prior, matched);
            let b = slice_read_u64_le_unchecked(current, matched);
            let ghost s1 = self.input@.subrange((src_start + matched) as int, (src_start + matched + 8) as int);
            let ghost s2 = self.input@.subrange((self.pos + matched) as int, (self.pos + matched + 8) as int);
            proof {
                assert(s1 =~= prior@.subrange(matched as int, (matched + 8) as int));
                assert(s2 =~= current@.subrange(matched as int, (matched + 8) as int));
            }
            let diff = a ^ b;
            if diff == 0 {
                proof {
                    lemma_u64_le_eq_bytes(s1, s2);
                    assert forall|m: int| 0 <= m < matched + 8
                        implies self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int]
                    by {
                        if m >= matched {
                            let j = m - matched;
                            assert(s1[j] == self.input@[(src_start + m) as int]);
                            assert(s2[j] == self.input@[(self.pos + m) as int]);
                        }
                    };
                }
                matched += 8;
            } else {
                let tz: u32 = diff.trailing_zeros();
                proof {
                    lemma_u64_le_xor_prefix_eq(s1, s2);
                }
                let eq_bytes: usize = proved_u32_to_usize(tz / 8);
                proof {
                    assert forall|m: int| 0 <= m < matched + eq_bytes
                        implies self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int]
                    by {
                        if m >= matched {
                            let j = m - matched;
                            assert(s1[j] == self.input@[(src_start + m) as int]);
                            assert(s2[j] == self.input@[(self.pos + m) as int]);
                        }
                    };
                }
                matched += eq_bytes;
                diverged = true;
                break;
            }
        }

        if !diverged {
            while matched < limit
                invariant
                    0 <= matched <= limit,
                    prior@ == self.input@.subrange(src_start as int, (src_start + limit) as int),
                    current@ == self.input@.subrange(self.pos as int, (self.pos + limit) as int),
                    limit <= MAX_MATCH_LEN,
                    1 <= distance <= self.pos,
                    src_start == self.pos - distance,
                    src_start < self.pos,
                    self.pos + limit <= self.input@.len(),
                    self.input@.len() <= usize::MAX / 2,
                    forall|m: int| 0 <= m < matched
                        ==> self.input@[(src_start + m) as int] == #[trigger] self.input@[(self.pos + m) as int],
                decreases limit - matched,
            {
                let x = *slice_get_unchecked(prior, matched);
                let y = *slice_get_unchecked(current, matched);
                if x != y {
                    break;
                }
                matched += 1;
            }
        }

        if matched < MIN_MATCH_LEN {
            return None;
        }

        self.flush_literals();

        let len_code: u8 = proved_usize_to_u8(matched - MIN_MATCH_LEN);
        let tag: u8 = 0x80u8 | len_code;
        let dist_code: u8 = proved_usize_to_u8(distance - 1);

        let ghost prefix = self.out@;
        let ghost mid = self.input@.subrange(0, self.pos as int);
        self.out.push2_unchecked(tag, dist_code);

        proof {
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
        self.out.into_vec()
    }
}

/// Preallocated LZ encoder with a three-byte collision filter and bounded match windows.
/// The proof covers lossless decoding and the output size. The historical
/// function name does not guarantee removal of machine-level checks.
pub fn encode_zero_check(input: &[u8]) -> (out: Vec<u8>)
    ensures
        decode_spec(out@, input@.len()) == Ok(input@),
        out@.len() <= 2 * input@.len(),
        out@.len() == 0 <==> input@.len() == 0,
{
    if input.is_empty() {
        assert(input@ =~= Seq::<u8>::empty());
        return Vec::new();
    }
    if input.len() > usize::MAX / 2 {
        return encode_verified(input);
    }

    let mut heuristic = HashWindowHeuristic::new();
    // One 24-bit prefix per hash slot, stored in 1 KiB of stack space.
    let mut keys = [0u32; HASH_TABLE_SIZE];
    let mut emitter = ZeroCheckEmitter::new(input);

    while emitter.pos < input.len()
        invariant
            emitter.inv(),
            emitter.input@ == input@,
        decreases input@.len() - emitter.pos,
    {
        let cur_pos = emitter.pos;
        let prop = heuristic.propose_and_record_zero_check(&mut keys, input, cur_pos);
        let emitted = match prop {
            Some((dist, max_len)) => emitter.try_emit_match(dist, max_len),
            None => None,
        };

        if let Some(_matched_len) = emitted {
            let next_pos = cur_pos + 1;
            if next_pos < emitter.pos {
                let _: Option<(usize, usize)> =
                    heuristic.propose_and_record_zero_check(&mut keys, input, next_pos);
            }
        } else {
            emitter.emit_literal();
        }
    }

    emitter.finish()
}

/// Composed end-to-end zero-check round-trip theorem:
/// follows purely from the verified contracts of [`encode_zero_check`] and [`decode_zero_check`].
pub fn round_trip_zero_check(input: &[u8]) -> (res: Result<Vec<u8>, DecodeError>)
    ensures
        spec_result_view(res) == Ok(input@),
{
    let encoded = encode_zero_check(input);
    decode_zero_check(encoded.as_slice(), input.len())
}

} // verus!
