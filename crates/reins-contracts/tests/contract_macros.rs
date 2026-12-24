//! Integration tests for `reins-contracts` attribute macros (`#[requires]`,
//! `#[ensures]`, `#[modifies]`), including early return, `?`, `old(...)`,
//! method receivers (`&self`, `&mut self`, `self`), and `const fn`.

use reins_contracts::reins::{self, ensures, modifies, requires};

#[requires(idx < buf.len())]
#[ensures(|ret| *ret <= buf.len())]
fn clamped_prefix(buf: &[u8], idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    idx
}

#[reins::requires(limit > 0)]
#[reins::ensures(|ret| ret.as_ref().is_none_or(|&v| v <= limit))]
fn checked_half(val: Option<usize>, limit: usize) -> Option<usize> {
    let v = val?;
    Some(v.min(limit))
}

#[reins::requires(x < 100)]
#[reins::ensures(|ret| *ret <= 100)]
const fn const_identity(x: usize) -> usize {
    x
}

struct Counter {
    val: usize,
}

impl Counter {
    #[modifies(self)]
    #[requires(delta <= 100)]
    #[ensures(|ret| *ret == old(self.val).saturating_add(delta) && self.val == *ret)]
    fn add(&mut self, delta: usize) -> usize {
        self.val = self.val.saturating_add(delta);
        self.val
    }

    #[ensures(|ret| *ret == old(self.val))]
    fn into_inner(self) -> usize {
        self.val
    }
}

#[requires(x > 0)]
fn always_checks_precondition(x: usize) -> usize {
    x
}

#[ensures(|ret| *ret > 0)]
fn broken_postcondition(early: bool) -> usize {
    if early {
        return 0;
    }
    0
}

#[test]
fn attribute_contracts_pass_on_valid_inputs() {
    assert_eq!(clamped_prefix(&[1, 2, 3], 0), 0);
    assert_eq!(clamped_prefix(&[1, 2, 3], 2), 2);
    assert_eq!(checked_half(None, 10), None);
    assert_eq!(checked_half(Some(42), 10), Some(10));
    assert_eq!(const_identity(5), 5);

    let mut c = Counter { val: 7 };
    assert_eq!(c.add(5), 12);
    assert_eq!(c.into_inner(), 12);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "contract precondition violated")]
fn requires_catches_invalid_caller_in_debug() {
    let _: usize = always_checks_precondition(0);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "contract postcondition violated")]
fn ensures_catches_early_return_violation_in_debug() {
    let _: usize = broken_postcondition(true);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "contract postcondition violated")]
fn ensures_catches_tail_return_violation_in_debug() {
    let _: usize = broken_postcondition(false);
}
