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

#[test]
fn bounded_buffer_matches_reference_without_partial_writes() {
    use reins_verus_kernel::{append_bounded, append_decimal_line};
    for n in [i64::MIN, -42, 0, 7, 100, i64::MAX] {
        let mut formatted = Vec::new();
        append_decimal_line(&mut formatted, n);
        assert_eq!(formatted, format!("{n}\n").as_bytes());
        for limit in 0..=25 {
            let mut buf = b"seed".to_vec();
            let mut expected = buf.clone();
            let fits = expected.len().saturating_add(formatted.len()) <= limit;
            if fits {
                expected.extend_from_slice(&formatted);
            }
            assert_eq!(append_bounded(&mut buf, &formatted, limit), fits);
            assert_eq!(buf, expected);
        }
    }
    let mut bytes = vec![255];
    assert!(append_bounded(&mut bytes, &[], 1));
    assert!(!append_bounded(&mut bytes, &[], 0));
    assert!(append_bounded(&mut bytes, &[0, 255], usize::MAX));
    assert_eq!(bytes, [255, 0, 255]);
}
