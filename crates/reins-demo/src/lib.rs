//! Reference demo for `rust-rattle-reins`.
//!
//! Demonstrates how to bring the core engineering principles of Anthropic's
//! Rattle (`https://github.com/anthropics/rattle`, Apache-2.0) into standard,
//! cross-platform Cargo/Rust:
//!
//! 1. [`spec_oracle`]: A minimal, dead-simple reference specification decoder
//!    ("Plain Oracle") that humans can audit in two minutes.
//! 2. [`fast_codec`]: An aggressively structured, zero-panic, zero-unchecked-index
//!    encoder/decoder separating untrusted search heuristics from a narrow
//!    validated emitter (directly inspired by `rattle/examples/zlib`).
//! 3. [`typestate`]: Compile-time protocol enforcement and type-level invariants
//!    (inspired by Rattle's linear types and `ghost` fields).

pub mod fast_codec;
pub mod spec_oracle;
pub mod typestate;

pub use fast_codec::{decode_fast, encode_fast};
pub use spec_oracle::{DecodeError, decode_oracle};
pub use typestate::{FrameBuilder, Open, Sealed};
