//! Canonical base-10 bytes. No leading zeroes and no sign on zero.
use vstd::prelude::*;

verus! {
pub open spec fn digits(n: nat) -> Seq<u8>
    decreases n,
{
    let digit = (48 + n % 10) as u8;
    if n < 10 { seq![digit] }
    else { digits(n / 10).push(digit) }
}

pub open spec fn decimal_bytes(n: int) -> Seq<u8> {
    if n < 0 { seq![45u8] + digits((-n) as nat) }
    else { digits(n as nat) }
}
}
