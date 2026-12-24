//! Zero-dependency, `#![no_std]`, cross-platform contract macros and invariant
//! newtypes for AI-governed Rust code.
//!
//! Conceptually inspired by Anthropic's Rattle project
//! (`https://github.com/anthropics/rattle`, Apache-2.0):
//! - Function contracts (`requires!`, `ensures!`, `invariant!`) express
//!   preconditions, postconditions, and loop/state invariants without runtime
//!   bloat in release builds.
//! - Invariant newtypes (`NonEmptySlice`, `BoundedUsize`) encode domain
//!   invariants into the Rust type system (mirroring Rattle's `ghost` fields).
//! - Under `#[cfg(kani)]`, contracts automatically lower to `kani::assume` and
//!   `kani::assert` for bounded model checking on Linux/macOS/WSL, while
//!   working natively on Windows/macOS/Linux with `debug_assert!` and `proptest`.

#![no_std]

/// Declares a function precondition (`requires`).
///
/// - Under `#[cfg(kani)]`: becomes `kani::assume(cond)` inside the callee body.
///   **Limitation (addressed in Phase 2):** body-level `kani::assume` does not
///   assert preconditions at call sites and can mask caller bugs; Phase 2 will
///   migrate to Kani's native `#[kani::requires]` function contracts.
/// - Under `#[cfg(debug_assertions)]`: checked with `debug_assert!`.
/// - In release builds (without Kani): compiles away to zero instructions.
#[macro_export]
macro_rules! requires {
    ($cond:expr $(,)?) => {{
        #[cfg(kani)]
        {
            kani::assume($cond);
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, "contract precondition violated: {}", stringify!($cond));
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
        }
    }};
    ($cond:expr, $($msg:tt)+) => {{
        #[cfg(kani)]
        {
            kani::assume($cond);
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, $($msg)+);
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
        }
    }};
}

/// Declares a function postcondition (`ensures`).
///
/// - Under `#[cfg(kani)]`: becomes `kani::assert(cond, ...)` (proved for all inputs).
/// - Under `#[cfg(debug_assertions)]`: checked with `debug_assert!`.
/// - In release builds (without Kani): compiles away to zero instructions.
#[macro_export]
macro_rules! ensures {
    ($cond:expr $(,)?) => {{
        #[cfg(kani)]
        {
            kani::assert($cond, concat!("contract postcondition violated: ", stringify!($cond)));
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, "contract postcondition violated: {}", stringify!($cond));
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
        }
    }};
    ($cond:expr, $($msg:tt)+) => {{
        #[cfg(kani)]
        {
            kani::assert($cond, concat!("contract postcondition violated: ", stringify!($cond)));
        }
        #[cfg(all(not(kani), debug_assertions))]
        {
            debug_assert!($cond, $($msg)+);
        }
        #[cfg(all(not(kani), not(debug_assertions)))]
        {
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
        }
    }};
}

/// Declares a loop or state invariant (`invariant`).
///
/// Checked in debug/test runs and verified under `#[cfg(kani)]`, with zero
/// overhead in release builds.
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
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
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
            #[inline(always)]
            fn __reins_typecheck_cond<F: FnOnce() -> bool>(_: F) {}
            __reins_typecheck_cond(|| $cond);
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
