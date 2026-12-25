//! Compile-time typestate & linear-like resource discipline (Assurance Level L2).
//!
//! Inspired by Rattle's linear types and type-level invariants
//! (`https://github.com/anthropics/rattle`, Apache-2.0):
//! - Calling methods in the wrong lifecycle state (e.g. reading a frame before
//!   sealing its header/checksum, or mutating a sealed frame) is rejected at
//!   **compile time** rather than panicking at runtime.
//! - Marking the builder `#[must_use]` enforces that callers cannot silently
//!   discard constructed frames (`unused_must_use = "forbid"`).
//! - Every `pub fn` carries a Kani function contract (`#[reins::requires]` /
//!   `#[reins::ensures]`) verified via `#[kani::proof_for_contract]`.

use std::marker::PhantomData;

use reins_contracts::{NonEmptySlice, reins};

/// Maximum preallocation hint accepted by [`FrameBuilder::new`] (16 MiB),
/// preventing `Vec::with_capacity` panics on adversarial `usize::MAX` hints.
const MAX_PREALLOC_HINT: usize = 16_777_216;

/// Marker state: frame is still accepting payload bytes.
#[derive(Debug)]
pub struct Open;

/// Marker state: frame has been sealed with its header & checksum and is immutable.
#[derive(Debug)]
pub struct Sealed;

/// A length-prefixed, checksummed frame whose lifecycle is enforced at compile time.
#[derive(Debug)]
#[must_use = "a FrameBuilder must be sealed and consumed rather than silently dropped"]
pub struct FrameBuilder<State> {
    buf: Vec<u8>,
    _state: PhantomData<State>,
}

/// Computes a safe initial buffer capacity for [`FrameBuilder::new`].
#[inline]
#[reins::ensures(|ret| *ret >= 8 && *ret <= MAX_PREALLOC_HINT.saturating_add(8))]
fn clamped_frame_capacity(capacity_hint: usize) -> usize {
    capacity_hint.min(MAX_PREALLOC_HINT).saturating_add(8)
}

/// Simple deterministic FNV-1a 32-bit checksum (zero external dependencies).
#[inline]
#[must_use]
#[reins::ensures(|ret| !bytes.is_empty() || *ret == 0x811C_9DC5)]
pub fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

impl FrameBuilder<Open> {
    /// Starts a new open frame with 4 reserved header bytes for the payload length.
    ///
    /// Clamps `capacity_hint` to [`MAX_PREALLOC_HINT`] so huge hints never cause
    /// a `Vec` capacity overflow panic.
    #[reins::ensures(|ret| ret.buf.len() == 4)]
    pub fn new(capacity_hint: usize) -> Self {
        let mut buf = Vec::with_capacity(clamped_frame_capacity(capacity_hint));
        buf.extend_from_slice(&[0u8; 4]);
        Self {
            buf,
            _state: PhantomData,
        }
    }

    /// Appends a guaranteed non-empty payload chunk.
    ///
    /// Taking [`NonEmptySlice`] pushes the emptiness check to the caller's
    /// boundary once, eliminating redundant runtime checks inside hot builders.
    #[reins::modifies(self, core::ptr::slice_from_raw_parts(self.buf.as_ptr(), self.buf.capacity()))]
    #[reins::requires(self.buf.len() >= 4)]
    #[reins::ensures(|_| self.buf.len() == old(self.buf.len()).saturating_add(chunk.len()))]
    pub fn push_non_empty(&mut self, chunk: NonEmptySlice<'_, u8>) {
        self.buf.push(*chunk.head());
        self.buf.extend_from_slice(chunk.tail());
    }

    /// Appends an arbitrary byte slice.
    #[reins::modifies(self, core::ptr::slice_from_raw_parts(self.buf.as_ptr(), self.buf.capacity()))]
    #[reins::requires(self.buf.len() >= 4)]
    #[reins::ensures(|_| self.buf.len() == old(self.buf.len()).saturating_add(bytes.len()))]
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Transitions `Open -> Sealed`, writing the payload length header and
    /// trailing FNV-1a checksum. Consumes `self` so the open builder can never
    /// be mutated again.
    #[reins::modifies(core::ptr::slice_from_raw_parts(self.buf.as_ptr(), self.buf.capacity()))]
    #[reins::ensures(|ret| match ret {
        Some(sealed) => sealed.buf.len() == old(self.buf.len()).saturating_add(4),
        None => true,
    })]
    pub fn seal(mut self) -> Option<FrameBuilder<Sealed>> {
        let payload_len = self.buf.len().checked_sub(4)?;
        let len_u32 = u32::try_from(payload_len).ok()?;
        let len_bytes = len_u32.to_le_bytes();

        // Write header without unchecked indexing.
        let header = self.buf.get_mut(..4)?;
        header.copy_from_slice(&len_bytes);

        let payload = self.buf.get(4..)?;
        let checksum = fnv1a_32(payload);
        self.buf.extend_from_slice(&checksum.to_le_bytes());

        Some(FrameBuilder {
            buf: self.buf,
            _state: PhantomData,
        })
    }
}

impl FrameBuilder<Sealed> {
    /// Returns the sealed wire bytes. Only available after [`FrameBuilder::seal`].
    #[inline]
    #[must_use]
    #[reins::ensures(|ret| ret.len() == self.buf.len())]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Consumes the sealed frame and returns its backing buffer.
    #[inline]
    #[must_use]
    #[reins::ensures(|ret| ret.len() == old(self.buf.len()))]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Verifies the wire frame's length header and trailing FNV-1a checksum.
    #[must_use]
    #[reins::ensures(|ret| match ret {
        Some(payload) => payload.len().saturating_add(8) == frame.len(),
        None => true,
    })]
    pub fn verify_wire(frame: &[u8]) -> Option<&[u8]> {
        let (header, rest) = frame.split_at_checked(4)?;
        let len_arr: [u8; 4] = header.try_into().ok()?;
        let expected_len = usize::try_from(u32::from_le_bytes(len_arr)).ok()?;

        let (payload, trailer) = rest.split_at_checked(expected_len)?;
        if trailer.len() != 4 {
            return None;
        }
        let csum_arr: [u8; 4] = trailer.try_into().ok()?;
        let expected_csum = u32::from_le_bytes(csum_arr);

        if fnv1a_32(payload) == expected_csum {
            Some(payload)
        } else {
            None
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves capacity clamping is panic-free and bounded across ALL 2^64 `usize` values.
    #[kani::proof_for_contract(clamped_frame_capacity)]
    fn verify_clamped_frame_capacity_contract() {
        let hint: usize = kani::any();
        let _: usize = clamped_frame_capacity(hint);
    }

    #[kani::proof_for_contract(fnv1a_32)]
    #[kani::unwind(4)]
    fn verify_fnv1a_32_contract() {
        if kani::any() {
            let _: u32 = fnv1a_32(&[]);
        } else {
            let pair: [u8; 2] = kani::any();
            let _: u32 = fnv1a_32(&pair);
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Open>::new)]
    #[kani::unwind(5)]
    fn verify_frame_builder_new_contract() {
        let _: FrameBuilder<Open> = FrameBuilder::new(0);
    }

    #[kani::proof_for_contract(FrameBuilder::<Open>::push_non_empty)]
    #[kani::unwind(4)]
    fn verify_frame_builder_push_non_empty_contract() {
        let mut builder = FrameBuilder::new(0);
        let two: [u8; 2] = kani::any();
        if let Some(ne) = NonEmptySlice::new(&two) {
            builder.push_non_empty(ne);
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Open>::push_bytes)]
    #[kani::unwind(4)]
    fn verify_frame_builder_push_bytes_contract() {
        let mut builder = FrameBuilder::new(0);
        if kani::any() {
            builder.push_bytes(&[]);
        } else {
            let two: [u8; 2] = kani::any();
            builder.push_bytes(&two);
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Open>::seal)]
    #[kani::stub_verified(fnv1a_32)]
    #[kani::unwind(5)]
    fn verify_frame_builder_seal_contract() {
        if kani::any() {
            let empty = FrameBuilder::new(0);
            let _: Option<FrameBuilder<Sealed>> = empty.seal();
        } else {
            let mut with_payload = FrameBuilder::new(2);
            let payload: [u8; 2] = kani::any();
            with_payload.push_bytes(&payload);
            let _: Option<FrameBuilder<Sealed>> = with_payload.seal();
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Sealed>::as_bytes)]
    #[kani::stub_verified(fnv1a_32)]
    #[kani::unwind(6)]
    fn verify_frame_builder_as_bytes_contract() {
        let mut builder = FrameBuilder::new(2);
        let b: u8 = kani::any();
        builder.push_bytes(&[b]);
        if let Some(sealed) = builder.seal() {
            let _: &[u8] = sealed.as_bytes();
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Sealed>::into_bytes)]
    #[kani::stub_verified(fnv1a_32)]
    #[kani::unwind(6)]
    fn verify_frame_builder_into_bytes_contract() {
        let mut builder = FrameBuilder::new(2);
        let b: u8 = kani::any();
        builder.push_bytes(&[b]);
        if let Some(sealed) = builder.seal() {
            let _: Vec<u8> = sealed.into_bytes();
        }
    }

    #[kani::proof_for_contract(FrameBuilder::<Sealed>::verify_wire)]
    #[kani::stub_verified(fnv1a_32)]
    #[kani::unwind(5)]
    fn verify_frame_builder_verify_wire_contract() {
        match kani::any::<u8>() {
            0 => {
                let _: Option<&[u8]> = FrameBuilder::<Sealed>::verify_wire(&[]);
            }
            1 => {
                let short: [u8; 3] = kani::any();
                let _: Option<&[u8]> = FrameBuilder::<Sealed>::verify_wire(&short);
            }
            2 => {
                let empty_frame: [u8; 8] = kani::any();
                let _: Option<&[u8]> = FrameBuilder::<Sealed>::verify_wire(&empty_frame);
            }
            _ => {
                let full_frame: [u8; 10] = kani::any();
                let _: Option<&[u8]> = FrameBuilder::<Sealed>::verify_wire(&full_frame);
            }
        }
    }
}
