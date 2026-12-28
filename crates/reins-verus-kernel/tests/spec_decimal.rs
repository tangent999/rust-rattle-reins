//! Exercise the consumer contract directly in the kernel's own coverage run.
use reins_verus_kernel::append_decimal;

#[test]
fn decimal_boundaries_and_consecutive_appends_preserve_the_prefix() {
    let mut bytes = b"prefix:".to_vec();
    let mut oracle = String::from("prefix:");
    let powers = (0..=18).flat_map(|e| {
        let power = 10i64.pow(e);
        [power.saturating_sub(1), power, power.saturating_add(1)]
    });
    for n in [i64::MIN, i64::MAX, 0]
        .into_iter()
        .chain(powers.flat_map(|n| [n, n.saturating_neg()]))
    {
        append_decimal(&mut bytes, n);
        oracle.push_str(&n.to_string());
        assert_eq!(bytes, oracle.as_bytes());
    }
}
