//! Compile-time typestate & linear-like resource discipline.
//!
//! Inspired by Rattle's linear types and type-level invariants
//! (`https://github.com/anthropics/rattle`, Apache-2.0):
//! - Calling methods in the wrong lifecycle state (e.g. reading a frame before
//!   sealing its header/checksum, or mutating a sealed frame) is rejected at
//!   **compile time** rather than panicking at runtime.
//! - Marking the builder `#[must_use]` enforces that callers cannot silently
//!   discard constructed frames (`unused_must_use = "forbid"`).

use std::marker::PhantomData;

use reins_contracts::{NonEmptySlice, ensures};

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

/// Simple deterministic FNV-1a 32-bit checksum (zero external dependencies).
#[inline]
#[must_use]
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
    pub fn new(capacity_hint: usize) -> Self {
        let mut buf = Vec::with_capacity(capacity_hint.saturating_add(8));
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
    pub fn push_non_empty(&mut self, chunk: NonEmptySlice<'_, u8>) {
        self.buf.push(*chunk.head());
        self.buf.extend_from_slice(chunk.tail());
    }

    /// Appends an arbitrary byte slice.
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Transitions `Open -> Sealed`, writing the payload length header and
    /// trailing FNV-1a checksum. Consumes `self` so the open builder can never
    /// be mutated again.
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

        ensures!(self.buf.len() == payload_len.saturating_add(8));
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
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Consumes the sealed frame and returns its backing buffer.
    #[inline]
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Verifies the wire frame's length header and trailing FNV-1a checksum.
    #[must_use]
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
