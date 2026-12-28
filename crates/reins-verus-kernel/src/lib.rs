//! Reference **Assurance Level L3** deductive-verification pilot kernel powered by Verus.
//!
//! Directly adapts the verified-kernel architecture of `anthropics/rattle/examples/zlib`
//! (Apache-2.0) into standard Cargo:
//! - [`spec_codec`] (**Protected `spec_*.rs`**): Human-auditable mathematical
//!   specification (`spec fn decode_spec`) mirroring `reins-demo::spec_oracle`.
//! - [`decode_kernel`]: Unbounded Verus-proved fast decoder (`decode_verified`)
//!   with RLE, non-overlapping, and exponential-doubling copy paths proved
//!   bit-exact against `decode_spec` for **all** input lengths and error cases.
//! - [`encode_kernel`]: Unbounded Verus-proved encoder (`encode_verified`)
//!   separating an untrusted match-search heuristic from a narrow verified
//!   emitter, plus the composed round-trip theorem (`round_trip_verified`).
//!
//! Verified via `cargo reins verus` (`cargo verus verify -- --no-cheating`, plus
//! static `check_api_safety` enforcement in `cargo reins`), with zero `unsafe`,
//! zero `assume`, zero `admit`, zero `external_body`, and zero `#[verus::trusted]`
//! holes. Exposes ordinary safe Rust APIs to the rest of the workspace.

pub mod decimal;
pub mod spec_decimal;
pub use decimal::{append_bounded, append_decimal, append_decimal_line};
pub mod decode_kernel;
pub mod encode_kernel;
pub mod perf_kernels;
pub mod spec_codec;
pub mod spec_kernels;

pub use decode_kernel::{decode_verified, decode_zero_check};
pub use encode_kernel::{
    encode_verified, encode_zero_check, round_trip_verified, round_trip_zero_check,
};
pub use perf_kernels::{VerifiedCsrMatrix, VerifiedIndexMap, VerifiedSortedVec};
pub use spec_codec::{
    DEFAULT_MAX_OUTPUT, DecodeError, MAX_DISTANCE, MAX_LITERAL_RUN, MAX_MATCH_LEN, MIN_MATCH_LEN,
};
