//! **PROTECTED TCB CRATE (`reins-proved-ops`)**
//!
//! Human-audited, Verus-specified execution primitives that lower **Assurance Level L3**
//! unbounded deductive proofs directly to Rattle-grade zero-bounds-check,
//! zero-zero-fill, LLVM-`assume`-guided machine code — **without ever granting
//! arbitrary `unsafe` to AI-generated L3 kernels**.
//!
//! ## Trust Model (P3-G)
//! - Protected by `reins.lock` (v3) SHA-256 hashing and `.github/CODEOWNERS`.
//! - `cargo reins` enforces that **ONLY L3 Verus-verified crates** may depend on
//!   `reins-proved-ops`, and every call site inside an L3 crate must live inside
//!   `verus! { ... }` and pass `cargo reins verus` (`--no-cheating`).
//! - L3 kernel crates keep `unsafe_code = "forbid"` in their own `Cargo.toml`!
//! - In debug/test/Miri builds (`cfg!(debug_assertions)`), every primitive checks
//!   its precondition dynamically via `debug_assert!`.
//! - In `--release` builds, every primitive compiles (`#[inline(always)]`) to raw
//!   unchecked loads/stores, uninitialized `Vec` spare-capacity writes, and
//!   `core::hint::assert_unchecked` / `unreachable_unchecked` with zero bounds checks.

#[cfg(verus_only)]
use vstd::bytes::{spec_u32_from_le_bytes, spec_u64_from_le_bytes};
use vstd::prelude::*;

#[cold]
#[inline(never)]
fn reserve_cold<T>(vec: &mut Vec<T>, additional: usize) {
    vec.reserve(additional);
}

/// Inline 8-byte unaligned word copy for short non-overlapping ranges (`<= 32` bytes),
/// avoiding external `memcpy` call/PLT overhead inside tight codec/parser loops while
/// delegating `> 32` byte blocks to native AVX2/NEON/ERMS `copy_nonoverlapping`.
///
/// # Safety
/// Caller must uphold `core::ptr::copy_nonoverlapping(src, dst, len)` preconditions.
#[inline(always)]
unsafe fn copy_nonoverlapping_fast(src: *const u8, dst: *mut u8, len: usize) {
    if len <= 32 {
        if len >= 16 {
            let tail_off = len.wrapping_sub(16);
            // SAFETY: `16 <= len <= 32`, so `[0..16)` and `[len-16..len)` cover `[0..len)`.
            unsafe {
                let a0 = core::ptr::read_unaligned(src.cast::<u64>());
                let a1 = core::ptr::read_unaligned(src.add(8).cast::<u64>());
                let b0 = core::ptr::read_unaligned(src.add(tail_off).cast::<u64>());
                let b1 = core::ptr::read_unaligned(src.add(tail_off.wrapping_add(8)).cast::<u64>());
                core::ptr::write_unaligned(dst.cast::<u64>(), a0);
                core::ptr::write_unaligned(dst.add(8).cast::<u64>(), a1);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u64>(), b0);
                core::ptr::write_unaligned(dst.add(tail_off.wrapping_add(8)).cast::<u64>(), b1);
            }
        } else if len >= 8 {
            let tail_off = len.wrapping_sub(8);
            // SAFETY: `8 <= len < 16`, so `[0..8)` and `[len-8..len)` cover `[0..len)`.
            unsafe {
                let w0 = core::ptr::read_unaligned(src.cast::<u64>());
                let w1 = core::ptr::read_unaligned(src.add(tail_off).cast::<u64>());
                core::ptr::write_unaligned(dst.cast::<u64>(), w0);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u64>(), w1);
            }
        } else if len >= 4 {
            let tail_off = len.wrapping_sub(4);
            // SAFETY: `4 <= len < 8`, so `[0..4)` and `[len-4..len)` cover `[0..len)`.
            unsafe {
                let w0 = core::ptr::read_unaligned(src.cast::<u32>());
                let w1 = core::ptr::read_unaligned(src.add(tail_off).cast::<u32>());
                core::ptr::write_unaligned(dst.cast::<u32>(), w0);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u32>(), w1);
            }
        } else if len >= 2 {
            let tail_off = len.wrapping_sub(2);
            // SAFETY: `2 <= len < 4`, so `[0..2)` and `[len-2..len)` cover `[0..len)`.
            unsafe {
                let w0 = core::ptr::read_unaligned(src.cast::<u16>());
                let w1 = core::ptr::read_unaligned(src.add(tail_off).cast::<u16>());
                core::ptr::write_unaligned(dst.cast::<u16>(), w0);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u16>(), w1);
            }
        } else if len == 1 {
            // SAFETY: `len == 1`.
            unsafe {
                dst.write(src.read());
            }
        }
    } else {
        // SAFETY: Caller upheld `copy_nonoverlapping` preconditions.
        unsafe {
            core::ptr::copy_nonoverlapping(src, dst, len);
        }
    }
}

/// Inline 8-byte broadcast fill for short RLE runs (`<= 32` bytes), delegating
/// longer runs to native AVX2/NEON/ERMS `write_bytes` (`memset`).
///
/// # Safety
/// Caller must uphold `core::ptr::write_bytes(dst, byte, count)` preconditions.
#[inline(always)]
unsafe fn write_bytes_fast(dst: *mut u8, byte: u8, count: usize) {
    if count <= 32 {
        if count >= 16 {
            let word = u64::from_ne_bytes([byte; 8]);
            let tail_off = count.wrapping_sub(16);
            // SAFETY: `16 <= count <= 32`.
            unsafe {
                core::ptr::write_unaligned(dst.cast::<u64>(), word);
                core::ptr::write_unaligned(dst.add(8).cast::<u64>(), word);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u64>(), word);
                core::ptr::write_unaligned(dst.add(tail_off.wrapping_add(8)).cast::<u64>(), word);
            }
        } else if count >= 8 {
            let word = u64::from_ne_bytes([byte; 8]);
            let tail_off = count.wrapping_sub(8);
            // SAFETY: `8 <= count < 16`.
            unsafe {
                core::ptr::write_unaligned(dst.cast::<u64>(), word);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u64>(), word);
            }
        } else if count >= 4 {
            let w32 = u32::from_ne_bytes([byte; 4]);
            let tail_off = count.wrapping_sub(4);
            // SAFETY: `4 <= count < 8`.
            unsafe {
                core::ptr::write_unaligned(dst.cast::<u32>(), w32);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u32>(), w32);
            }
        } else if count >= 2 {
            let w16 = u16::from_ne_bytes([byte; 2]);
            let tail_off = count.wrapping_sub(2);
            // SAFETY: `2 <= count < 4`.
            unsafe {
                core::ptr::write_unaligned(dst.cast::<u16>(), w16);
                core::ptr::write_unaligned(dst.add(tail_off).cast::<u16>(), w16);
            }
        } else if count == 1 {
            // SAFETY: `count == 1`.
            unsafe {
                dst.write(byte);
            }
        }
    } else {
        // SAFETY: Caller upheld `write_bytes` preconditions.
        unsafe {
            core::ptr::write_bytes(dst, byte, count);
        }
    }
}

verus! {

/// Proved zero-bounds-check slice read.
///
/// Caller MUST deductively prove `idx < s@.len()` under Verus (`--no-cheating`).
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn slice_get_unchecked<T>(s: &[T], idx: usize) -> (r: &T)
    requires
        idx < s@.len(),
    ensures
        *r == s@[idx as int],
{
    debug_assert!(idx < s.len(), "slice_get_unchecked out of bounds");
    // SAFETY: Caller proved `idx < s@.len()` under Verus `--no-cheating`.
    unsafe { s.get_unchecked(idx) }
}

/// Proved zero-bounds-check slice element write.
///
/// Caller MUST deductively prove `idx < old(s)@.len()` under Verus (`--no-cheating`).
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn slice_set_unchecked<T>(s: &mut [T], idx: usize, val: T)
    requires
        idx < old(s)@.len(),
    ensures
        final(s)@ == old(s)@.update(idx as int, val),
{
    debug_assert!(idx < s.len(), "slice_set_unchecked out of bounds");
    // SAFETY: Caller proved `idx < old(s)@.len()` under Verus `--no-cheating`.
    unsafe {
        *s.get_unchecked_mut(idx) = val;
    }
}

/// Proved zero-bounds-check fixed-size array read.
///
/// Caller MUST deductively prove `idx < N` under Verus (`--no-cheating`).
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn array_get_unchecked<T, const N: usize>(ar: &[T; N], idx: usize) -> (r: &T)
    requires
        idx < N,
    ensures
        *r == ar@[idx as int],
{
    debug_assert!(idx < N, "array_get_unchecked out of bounds");
    // SAFETY: Caller proved `idx < N` under Verus `--no-cheating`.
    unsafe { ar.get_unchecked(idx) }
}

/// Proved zero-bounds-check fixed-size array write.
///
/// Caller MUST deductively prove `idx < N` under Verus (`--no-cheating`).
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn array_set_unchecked<T, const N: usize>(ar: &mut [T; N], idx: usize, val: T)
    requires
        idx < N,
    ensures
        final(ar)@ == old(ar)@.update(idx as int, val),
{
    debug_assert!(idx < N, "array_set_unchecked out of bounds");
    // SAFETY: Caller proved `idx < N` under Verus `--no-cheating`.
    unsafe {
        *ar.get_unchecked_mut(idx) = val;
    }
}

/// Proved zero-bounds-check unaligned 4-byte little-endian `u32` load.
///
/// Lowers to a single unaligned `mov` instruction on x86-64/ARM64 with zero
/// slice-construction or bounds-check overhead.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn slice_read_u32_le_unchecked(s: &[u8], offset: usize) -> (val: u32)
    requires
        offset + 4 <= s@.len(),
    ensures
        val == spec_u32_from_le_bytes(s@.subrange(offset as int, (offset + 4) as int)),
{
    debug_assert!(
        offset.checked_add(4).is_some_and(|end| end <= s.len()),
        "slice_read_u32_le_unchecked out of bounds"
    );
    // SAFETY: Caller proved `offset + 4 <= s@.len()`, so all 4 bytes at
    // `s.as_ptr().add(offset)` lie within the borrowed slice allocation.
    let raw = unsafe { core::ptr::read_unaligned(s.as_ptr().add(offset).cast::<u32>()) };
    u32::from_le(raw)
}

/// Proved zero-bounds-check unaligned 8-byte little-endian `u64` load.
///
/// Lowers to a single unaligned 64-bit `mov` instruction on x86-64/ARM64 with
/// zero slice-construction or bounds-check overhead.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn slice_read_u64_le_unchecked(s: &[u8], offset: usize) -> (val: u64)
    requires
        offset + 8 <= s@.len(),
    ensures
        val == spec_u64_from_le_bytes(s@.subrange(offset as int, (offset + 8) as int)),
{
    debug_assert!(
        offset.checked_add(8).is_some_and(|end| end <= s.len()),
        "slice_read_u64_le_unchecked out of bounds"
    );
    // SAFETY: Caller proved `offset + 8 <= s@.len()`, so all 8 bytes at
    // `s.as_ptr().add(offset)` lie within the borrowed slice allocation.
    let raw = unsafe { core::ptr::read_unaligned(s.as_ptr().add(offset).cast::<u64>()) };
    u64::from_le(raw)
}

/// Translates a Verus-proved invariant directly into an LLVM `llvm.assume(cond)`
/// optimization hint (`core::hint::assert_unchecked`).
///
/// Unlike Verus's forbidden `assume(...)`, `proved_assume` **requires** Z3 to
/// mathematically prove `cond == true` at the call site before LLVM may rely on it.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_assume(cond: bool)
    requires
        cond,
{
    debug_assert!(cond, "proved_assume condition violated");
    // SAFETY: Caller deductively proved `cond == true` under Verus `--no-cheating`.
    unsafe {
        core::hint::assert_unchecked(cond);
    }
}

/// Branchless conditional selection (`core::hint::select_unpredictable`,
/// Rust 1.88+) lowering to hardware `cmov`/`csel` to eliminate branch
/// mispredictions in data-dependent searches.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_select_unpredictable<T>(cond: bool, true_val: T, false_val: T) -> (r: T)
    ensures
        r == if cond { true_val } else { false_val },
{
    core::hint::select_unpredictable(cond, true_val, false_val)
}

/// Proved unreachable control-flow point (`core::hint::unreachable_unchecked`).
///
/// Caller MUST prove `false` (a logical contradiction) on the current branch.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_unreachable<T>() -> (r: T)
    requires
        false,
{
    debug_assert!(false, "proved_unreachable entered");
    // SAFETY: Caller deductively proved this branch is unreachable (`requires false`).
    unsafe { core::hint::unreachable_unchecked() }
}

/// Proved overflow-free `usize` addition emitting LLVM `add nuw`.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_add(a: usize, b: usize) -> (r: usize)
    requires
        a + b <= usize::MAX,
    ensures
        r == a + b,
{
    debug_assert!(a.checked_add(b).is_some(), "proved_add overflow");
    // SAFETY: Caller proved `a + b <= usize::MAX`.
    unsafe { a.unchecked_add(b) }
}

/// Proved underflow-free `usize` subtraction emitting LLVM `sub nuw`.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_sub(a: usize, b: usize) -> (r: usize)
    requires
        b <= a,
    ensures
        r == a - b,
{
    debug_assert!(b <= a, "proved_sub underflow");
    // SAFETY: Caller proved `b <= a`.
    unsafe { a.unchecked_sub(b) }
}

/// Proved lossless `usize -> u8` narrowing with zero branch or `try_from` check.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_usize_to_u8(val: usize) -> (b: u8)
    requires
        val <= 255,
    ensures
        b as nat == val as nat,
{
    debug_assert!(val <= 255, "proved_usize_to_u8 value exceeds u8::MAX");
    let [low, ..] = val.to_le_bytes();
    low
}

/// Proved lossless `u32 -> usize` widening with zero runtime check on 32/64-bit targets.
#[verus::trusted]
#[verifier::external_body]
#[inline(always)]
pub fn proved_u32_to_usize(val: u32) -> (r: usize)
    requires
        val <= usize::MAX,
    ensures
        r as nat == val as nat,
{
    match usize::try_from(val) {
        Ok(v) => v,
        Err(_) => {
            debug_assert!(false, "proved_u32_to_usize exceeded usize::MAX");
            // SAFETY: Caller proved `val <= usize::MAX`.
            unsafe { core::hint::unreachable_unchecked() }
        }
    }
}

/// Capacity-tracked output buffer that lowers Verus length/capacity invariants
/// into **zero-capacity-check, zero-bounds-check, zero-zero-fill** writes into
/// uninitialized spare capacity.
///
/// Internally wraps a standard `Vec<T>` with private fields so `spec_cap()` is a
/// strictly non-decreasing, sound lower bound on `self.vec.capacity()`.
#[verus::trusted]
#[verifier::external_body]
#[verifier::accept_recursive_types(T)]
pub struct ProvedBuf<T> {
    vec: Vec<T>,
}

impl<T> View for ProvedBuf<T> {
    type V = Seq<T>;

    #[verus::trusted]
    uninterp spec fn view(&self) -> Seq<T>;
}

impl<T> ProvedBuf<T> {
    /// Guaranteed lower bound on the backing `Vec`'s allocated capacity.
    #[verus::trusted]
    pub uninterp spec fn spec_cap(&self) -> nat;

    /// Allocates an empty buffer with at least `cap` elements of capacity.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn with_capacity(cap: usize) -> (b: Self)
        ensures
            b@ == Seq::<T>::empty(),
            b.spec_cap() >= cap as nat,
    {
        Self {
            vec: Vec::with_capacity(cap),
        }
    }

    /// Returns the number of initialized elements currently in the buffer.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    #[must_use]
    pub fn len(&self) -> (n: usize)
        ensures
            n == self@.len(),
            n as nat <= self.spec_cap(),
    {
        self.vec.len()
    }

    /// Returns `true` if the buffer contains no initialized elements.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    #[must_use]
    pub fn is_empty(&self) -> (b: bool)
        ensures
            b == (self@.len() == 0),
    {
        self.vec.is_empty()
    }

    /// Borrows the initialized elements as a slice.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    #[must_use]
    pub fn as_slice(&self) -> (s: &[T])
        ensures
            s@ == self@,
    {
        self.vec.as_slice()
    }

    /// Ensures room for at least `additional` more elements without reallocating
    /// if spare capacity already suffices.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn ensure_spare(&mut self, additional: usize)
        requires
            old(self)@.len() + additional <= usize::MAX,
        ensures
            final(self)@ == old(self)@,
            final(self).spec_cap() >= old(self).spec_cap(),
            final(self).spec_cap() >= old(self)@.len() + additional,
    {
        let spare = self.vec.capacity().wrapping_sub(self.vec.len());
        if spare < additional {
            reserve_cold(&mut self.vec, additional);
        }
    }

    /// Proved zero-bounds-check element read.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn get_unchecked(&self, idx: usize) -> (r: &T)
        requires
            idx < self@.len(),
        ensures
            *r == self@[idx as int],
    {
        debug_assert!(idx < self.vec.len(), "ProvedBuf::get_unchecked out of bounds");
        // SAFETY: Caller proved `idx < self@.len()`.
        unsafe { self.vec.get_unchecked(idx) }
    }

    /// Appends one element directly into pre-reserved spare capacity with
    /// **zero capacity check and zero reallocation branch**.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn push_unchecked(&mut self, val: T)
        requires
            old(self)@.len() < old(self).spec_cap(),
        ensures
            final(self)@ == old(self)@.push(val),
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let len = self.vec.len();
        debug_assert!(
            len < self.vec.capacity(),
            "ProvedBuf::push_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `len < self.spec_cap() <= self.vec.capacity()`.
        // Writing initializes slot `len`, and `set_len(len + 1)` publishes it.
        unsafe {
            self.vec.as_mut_ptr().add(len).write(val);
            self.vec.set_len(len.unchecked_add(1));
        }
    }

    /// Consumes the buffer and returns the underlying `Vec<T>` in `O(1)` with
    /// zero copying.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn into_vec(self) -> (v: Vec<T>)
        ensures
            v@ == self@,
    {
        self.vec
    }
}

impl ProvedBuf<u8> {
    /// Appends two bytes directly into pre-reserved spare capacity with a
    /// single `set_len` and zero capacity checks.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn push2_unchecked(&mut self, b0: u8, b1: u8)
        requires
            old(self)@.len() + 2 <= old(self).spec_cap(),
        ensures
            final(self)@ =~= old(self)@ + seq![b0, b1],
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let len = self.vec.len();
        debug_assert!(
            self.vec.capacity().wrapping_sub(len) >= 2,
            "ProvedBuf::push2_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `len + 2 <= self.spec_cap() <= self.vec.capacity()`.
        unsafe {
            let dst = self.vec.as_mut_ptr().add(len);
            dst.write(b0);
            dst.add(1).write(b1);
            self.vec.set_len(len.unchecked_add(2));
        }
    }

    /// Copies `src[start..start + len]` directly into uninitialized spare
    /// capacity via `copy_nonoverlapping` (`memcpy`), with zero bounds checks,
    /// zero capacity checks, and zero prior zero-initialization.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn extend_from_subslice_unchecked(&mut self, src: &[u8], start: usize, len: usize)
        requires
            start + len <= src@.len(),
            old(self)@.len() + len <= old(self).spec_cap(),
        ensures
            final(self)@ =~= old(self)@ + src@.subrange(start as int, (start + len) as int),
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let old_len = self.vec.len();
        debug_assert!(
            start.checked_add(len).is_some_and(|end| end <= src.len()),
            "ProvedBuf::extend_from_subslice_unchecked source out of bounds"
        );
        debug_assert!(
            self.vec.capacity().wrapping_sub(old_len) >= len,
            "ProvedBuf::extend_from_subslice_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `start + len <= src.len()` and
        // `old_len + len <= capacity`. `src` (shared borrow) cannot overlap
        // `self.vec` (exclusive borrow).
        unsafe {
            copy_nonoverlapping_fast(
                src.as_ptr().add(start),
                self.vec.as_mut_ptr().add(old_len),
                len,
            );
            self.vec.set_len(old_len.unchecked_add(len));
        }
    }

    /// Writes a 1-byte header `tag` followed immediately by `src[start..start + len]`
    /// into uninitialized spare capacity in a single unchecked operation.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn extend_tag_and_subslice_unchecked(
        &mut self,
        tag: u8,
        src: &[u8],
        start: usize,
        len: usize,
    )
        requires
            start + len <= src@.len(),
            old(self)@.len() + 1 + len <= old(self).spec_cap(),
        ensures
            final(self)@ =~= old(self)@ + seq![tag]
                + src@.subrange(start as int, (start + len) as int),
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let old_len = self.vec.len();
        debug_assert!(
            start.checked_add(len).is_some_and(|end| end <= src.len()),
            "ProvedBuf::extend_tag_and_subslice_unchecked source out of bounds"
        );
        debug_assert!(
            len.checked_add(1)
                .is_some_and(|n| self.vec.capacity().wrapping_sub(old_len) >= n),
            "ProvedBuf::extend_tag_and_subslice_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `start + len <= src.len()` and
        // `old_len + 1 + len <= capacity`.
        unsafe {
            let dst = self.vec.as_mut_ptr().add(old_len);
            dst.write(tag);
            copy_nonoverlapping_fast(src.as_ptr().add(start), dst.add(1), len);
            self.vec.set_len(old_len.unchecked_add(1).unchecked_add(len));
        }
    }

    /// Fills `count` copies of `byte` directly into uninitialized spare capacity
    /// via `write_bytes` (`memset`), eliminating `Vec::resize` length checks.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn extend_repeat_unchecked(&mut self, byte: u8, count: usize)
        requires
            old(self)@.len() + count <= old(self).spec_cap(),
        ensures
            final(self)@ =~= old(self)@ + Seq::new(count as nat, |_i: int| byte),
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let old_len = self.vec.len();
        debug_assert!(
            self.vec.capacity().wrapping_sub(old_len) >= count,
            "ProvedBuf::extend_repeat_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `old_len + count <= capacity`.
        unsafe {
            write_bytes_fast(self.vec.as_mut_ptr().add(old_len), byte, count);
            self.vec.set_len(old_len.unchecked_add(count));
        }
    }

    /// Copies a strictly non-overlapping initialized prefix slice
    /// `self[start..start + len]` directly onto the uninitialized tail of `self`
    /// via `copy_nonoverlapping` (`memcpy`), completely eliminating the redundant
    /// `Vec::resize(target_len, 0)` zero-fill pass and `memmove` overlap checks.
    #[verus::trusted]
    #[verifier::external_body]
    #[inline(always)]
    pub fn extend_from_within_unchecked(&mut self, start: usize, len: usize)
        requires
            start + len <= old(self)@.len(),
            old(self)@.len() + len <= old(self).spec_cap(),
        ensures
            final(self)@ =~= old(self)@ + old(self)@.subrange(start as int, (start + len) as int),
            final(self).spec_cap() == old(self).spec_cap(),
    {
        let old_len = self.vec.len();
        debug_assert!(
            start.checked_add(len).is_some_and(|end| end <= old_len),
            "ProvedBuf::extend_from_within_unchecked source range out of bounds or overlapping"
        );
        debug_assert!(
            self.vec.capacity().wrapping_sub(old_len) >= len,
            "ProvedBuf::extend_from_within_unchecked exceeded capacity"
        );
        // SAFETY: Caller proved `start + len <= old_len` and
        // `old_len + len <= capacity`. Therefore `[start, start + len)` and
        // `[old_len, old_len + len)` are disjoint regions within the same
        // allocation, satisfying `copy_nonoverlapping`'s strict preconditions.
        unsafe {
            let base = self.vec.as_mut_ptr();
            copy_nonoverlapping_fast(base.add(start), base.add(old_len), len);
            self.vec.set_len(old_len.unchecked_add(len));
        }
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proved_ops_slice_array_vec_and_word_loads() {
        let mut arr = [10u64, 20, 30, 40];
        assert_eq!(*array_get_unchecked(&arr, 2), 30);
        array_set_unchecked(&mut arr, 2, 99);
        assert_eq!(*slice_get_unchecked(&arr, 2), 99);
        slice_set_unchecked(&mut arr, 1, 77);
        assert_eq!(arr, [10, 77, 99, 40]);

        let mut vec = vec![1u32, 2, 3];
        assert_eq!(*slice_get_unchecked(vec.as_slice(), 1), 2);
        slice_set_unchecked(vec.as_mut_slice(), 1, 42);
        assert_eq!(vec, vec![1, 42, 3]);

        let bytes = [0x11u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99];
        assert_eq!(slice_read_u32_le_unchecked(&bytes, 1), 0x5544_3322);
        assert_eq!(
            slice_read_u64_le_unchecked(&bytes, 1),
            0x9988_7766_5544_3322
        );

        proved_assume(arr[0] == 10);
        assert_eq!(proved_add(12, 30), 42);
        assert_eq!(proved_sub(42, 12), 30);
        assert_eq!(proved_usize_to_u8(255), 255u8);
        assert_eq!(proved_u32_to_usize(7), 7usize);
        assert_eq!(proved_select_unpredictable(true, 11usize, 22usize), 11);
        assert_eq!(proved_select_unpredictable(false, 11usize, 22usize), 22);
    }

    #[test]
    fn proved_buf_uninit_operations_are_exact() {
        let mut buf = ProvedBuf::<u8>::with_capacity(0);
        assert!(buf.is_empty());
        buf.ensure_spare(16);
        buf.extend_tag_and_subslice_unchecked(0x02, b"xyzabc", 3, 3);
        buf.push2_unchecked(0x80, 0x02);
        assert!(!buf.is_empty());
        assert_eq!(buf.len(), 6);
        assert_eq!(buf.as_slice(), &[0x02, b'a', b'b', b'c', 0x80, 0x02]);
        assert_eq!(*buf.get_unchecked(1), b'a');
        assert_eq!(buf.into_vec(), vec![0x02, b'a', b'b', b'c', 0x80, 0x02]);

        let mut out = ProvedBuf::<u8>::with_capacity(4);
        out.extend_from_subslice_unchecked(b"hello", 0, 2); // "he"
        out.ensure_spare(10);
        out.extend_repeat_unchecked(b'l', 3); // "helll"
        out.extend_from_within_unchecked(0, 5); // "helllhelll"
        assert_eq!(out.into_vec(), b"helllhelll".to_vec());

        let mut nums = ProvedBuf::<u64>::with_capacity(3);
        nums.push_unchecked(100);
        nums.push_unchecked(200);
        nums.push_unchecked(300);
        assert_eq!(nums.into_vec(), vec![100, 200, 300]);

        // Exhaustively verify inline 8-byte/4-byte/2-byte/1-byte & fallback (>136) paths.
        let src: Vec<u8> = (0..220u8).collect();
        for &n in &[
            0usize, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 17, 63, 64, 136, 137, 200,
        ] {
            let mut copy_buf = ProvedBuf::<u8>::with_capacity(n);
            copy_buf.extend_from_subslice_unchecked(&src, 5, n);
            assert_eq!(copy_buf.into_vec(), src[5..5 + n].to_vec());

            let mut fill_buf = ProvedBuf::<u8>::with_capacity(n);
            fill_buf.extend_repeat_unchecked(0xA5, n);
            assert_eq!(fill_buf.into_vec(), vec![0xA5u8; n]);
        }
    }
}
