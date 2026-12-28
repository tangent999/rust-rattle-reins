//! Append signed decimal text to an existing buffer. Capacity is owned by the caller.
use vstd::prelude::*;

#[cfg(verus_only)]
use crate::spec_decimal::{decimal_bytes, digits};

verus! {
fn magnitude(out: &mut Vec<u8>, n: u64)
    ensures final(out)@ == old(out)@ + digits(n as nat),
    decreases n,
{
    if n >= 10 {
        magnitude(out, n / 10);
    }
    let digit = 48u8 + (n % 10) as u8;
    out.push(digit);
    proof {
        assert(out@ =~= old(out)@ + digits(n as nat));
    }
}

pub fn append_decimal(out: &mut Vec<u8>, n: i64)
    ensures final(out)@ == old(out)@ + decimal_bytes(n as int),
{
    if n < 0 {
        out.push(45);
        // Shift first to cover i64::MIN without negating it.
        if let Ok(value) = u64::try_from(-(n + 1)) {
            magnitude(out, value + 1);
        }
    } else if let Ok(value) = u64::try_from(n) {
        magnitude(out, value);
    }
    proof {
        assert(out@ =~= old(out)@ + decimal_bytes(n as int));
    }
}

/// Write exactly one signed base-10 integer followed by LF, preserving the prefix.
pub fn append_decimal_line(out: &mut Vec<u8>, n: i64)
    ensures final(out)@ == (old(out)@ + decimal_bytes(n as int)).push(10u8),
{
    append_decimal(out, n);
    out.push(10);
}

/// Append the entire slice iff the resulting length is within the caller's
/// byte limit. The limit includes any existing prefix. Allocation can still fail.
pub fn append_bounded(out: &mut Vec<u8>, bytes: &[u8], limit: usize) -> (ok: bool)
    ensures
        ok == (old(out)@.len() + bytes@.len() <= limit),
        final(out)@ == (if ok { old(out)@ + bytes@ } else { old(out)@ }),
{
    if out.len() > limit || bytes.len() > limit - out.len() {
        return false;
    }
    out.extend_from_slice(bytes);
    true
}
}
