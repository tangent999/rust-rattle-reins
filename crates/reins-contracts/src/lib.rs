//! `#![no_std]`, cross-platform contract attributes, loop invariants, and
//! invariant newtypes for AI-governed Rust code.
//!
//! Conceptually inspired by Anthropic's Rattle project
//! (`https://github.com/anthropics/rattle`, Apache-2.0):
//! - **Function contract attributes** (`#[requires]`, `#[ensures]`,
//!   `#[modifies]`): expand to Kani native function contracts
//!   (`#[kani::requires]`, `#[kani::ensures]`, `#[kani::modifies]`, verified
//!   via `cargo kani -Z function-contracts`) under `#[cfg(kani)]`, to
//!   `debug_assert!` across all return paths in debug/test builds, and to
//!   **zero instructions** in release builds.
//! - **Loop invariants & compile-time checks** (`invariant!`,
//!   `compile_assert!`): verify loop/state invariants in debug and Kani runs.
//! - **Invariant newtypes** (`NonEmptySlice`, `BoundedUsize`): encode domain
//!   invariants into the Rust type system (mirroring Rattle's `ghost` fields).

#![no_std]

/// Attribute contract macros (`#[reins::requires]`, `#[reins::ensures]`,
/// `#[reins::modifies]`) targeting Kani native function contracts
/// (`-Z function-contracts`) and Rust's experimental `core::contracts`.
///
/// Import either as `use reins_contracts::reins;` (then write
/// `#[reins::requires(...)]`) or `use reins_contracts::reins::{requires, ensures, modifies};`
/// (then write `#[requires(...)]`).
#[cfg(feature = "macros")]
pub mod reins {
    pub use reins_contracts_macros::{ensures, modifies, requires};
}

#[cfg(feature = "macros")]
pub use reins_contracts_macros::modifies;

/// Internal helper used by `#[requires]` in release mode to ensure contract
/// expressions still type-check without executing at runtime.
#[doc(hidden)]
#[inline(always)]
pub fn __typecheck_cond<F: FnOnce() -> bool>(_: F) {}

/// Internal helper used by `#[ensures]` in debug/test builds to evaluate the
/// function body without triggering `clippy::redundant_closure_call`.
#[doc(hidden)]
#[inline(always)]
pub fn __eval_body<T, F: FnOnce() -> T>(body: F) -> T {
    body()
}

/// Internal helper used by `#[ensures]` in debug/test builds to evaluate a
/// postcondition closure on `&T` without triggering `clippy::redundant_closure_call`.
#[doc(hidden)]
#[inline(always)]
pub fn __check_ensures<T, F: FnOnce(&T) -> bool>(result: &T, pred: F) -> bool {
    pred(result)
}

/// Deprecated statement-level precondition macro.
///
/// Prefer the attribute macro `#[reins_contracts::requires(...)]`, which lowers
/// to Kani's native `#[kani::requires]` function contracts (asserted at call
/// sites, assumed inside `#[kani::proof_for_contract]`).
///
/// **Soundness fix (Phase 2):** Under `#[cfg(kani)]`, this deprecated macro now
/// expands to `kani::assert` instead of `kani::assume` so it can never silently
/// mask caller bugs as vacuous proofs.
#[deprecated(
    since = "0.2.0",
    note = "use the attribute macro `#[reins_contracts::reins::requires(...)]` for sound Kani function contracts"
)]
#[macro_export]
macro_rules! requires {
    ($cond:expr $(,)?) => {{
        #[cfg(kani)]
        {
            kani::assert(
                $cond,
                concat!("contract precondition violated: ", stringify!($cond)),
            );
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, "contract precondition violated: {}", stringify!($cond));
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
    ($cond:expr, $($msg:tt)+) => {{
        #[cfg(kani)]
        {
            kani::assert(
                $cond,
                concat!("contract precondition violated: ", stringify!($cond)),
            );
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, $($msg)+);
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
}

/// Deprecated statement-level postcondition macro.
///
/// Prefer the attribute macro `#[reins_contracts::ensures(|ret| ...)]`, which
/// checks every return path in debug/test builds and lowers to Kani's native
/// `#[kani::ensures]` function contracts under `#[cfg(kani)]`.
#[deprecated(
    since = "0.2.0",
    note = "use the attribute macro `#[reins_contracts::reins::ensures(|ret| ...)]` for sound Kani function contracts"
)]
#[macro_export]
macro_rules! ensures {
    ($cond:expr $(,)?) => {{
        #[cfg(kani)]
        {
            kani::assert(
                $cond,
                concat!("contract postcondition violated: ", stringify!($cond)),
            );
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, "contract postcondition violated: {}", stringify!($cond));
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
    ($cond:expr, $($msg:tt)+) => {{
        #[cfg(kani)]
        {
            kani::assert(
                $cond,
                concat!("contract postcondition violated: ", stringify!($cond)),
            );
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, $($msg)+);
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
}

/// Declares a loop or state invariant (`invariant`).
///
/// Checked in debug/test runs and verified via `kani::assert` under
/// `#[cfg(kani)]`, with zero overhead in release builds.
#[macro_export]
macro_rules! invariant {
    ($cond:expr $(,)?) => {{
        #[cfg(kani)]
        {
            kani::assert($cond, concat!("invariant violated: ", stringify!($cond)));
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, "invariant violated: {}", stringify!($cond));
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
    ($cond:expr, $($msg:tt)+) => {{
        #[cfg(kani)]
        {
            kani::assert($cond, concat!("invariant violated: ", stringify!($cond)));
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, $($msg)+);
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            $crate::__typecheck_cond(|| $cond);
        }
    }};
}

/// Compile-time layout or constant assertion (fails at compile time on all
/// architectures and operating systems).
#[macro_export]
macro_rules! compile_assert {
    ($cond:expr $(,)?) => {
        const {
            assert!($cond);
        }
    };
    ($cond:expr, $msg:literal $(,)?) => {
        const {
            assert!($cond, $msg);
        }
    };
}

/// A borrowed slice guaranteed at the type level to contain at least one element.
///
/// Mirrors Rattle's invariant-carrying structs: callers validate emptiness once
/// at the boundary (`NonEmptySlice::new`), and all downstream consumers access
/// `head()` / `tail()` without `Option`, `.unwrap()`, or redundant branches.
#[derive(Debug, PartialEq, Eq)]
pub struct NonEmptySlice<'a, T> {
    head: &'a T,
    tail: &'a [T],
}

impl<T> Copy for NonEmptySlice<'_, T> {}
impl<T> Clone for NonEmptySlice<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, T> NonEmptySlice<'a, T> {
    /// Constructs a `NonEmptySlice` if `slice` has at least one element.
    #[inline]
    #[must_use]
    pub const fn new(slice: &'a [T]) -> Option<Self> {
        match slice.split_first() {
            Some((head, tail)) => Some(Self { head, tail }),
            None => None,
        }
    }

    /// Returns the first element unconditionally (guaranteed to exist).
    #[inline]
    #[must_use]
    pub const fn head(&self) -> &'a T {
        self.head
    }

    /// Returns all elements after the first.
    #[inline]
    #[must_use]
    pub const fn tail(&self) -> &'a [T] {
        self.tail
    }

    /// Returns the total length (always `>= 1`).
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.tail.len().saturating_add(1)
    }

    /// Always returns `false` because a `NonEmptySlice` is never empty.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }
}

/// An integer guaranteed at the type level to satisfy `MIN <= value <= MAX`.
///
/// Useful for encoding domain bounds (e.g., match lengths, window distances,
/// compression levels) once at the API boundary so internal hot loops never
/// need defensive checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BoundedUsize<const MIN: usize, const MAX: usize> {
    value: usize,
}

impl<const MIN: usize, const MAX: usize> BoundedUsize<MIN, MAX> {
    /// Creates a bounded value if `MIN <= value <= MAX`.
    #[inline]
    #[must_use]
    pub const fn new(value: usize) -> Option<Self> {
        const {
            assert!(MIN <= MAX, "BoundedUsize requires MIN <= MAX");
        }
        if value >= MIN && value <= MAX {
            Some(Self { value })
        } else {
            None
        }
    }

    /// Returns the validated inner value.
    #[inline]
    #[must_use]
    pub const fn get(self) -> usize {
        self.value
    }
}
