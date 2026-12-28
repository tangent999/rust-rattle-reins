//! Sample consumer of the verified kernel. Validate the entire input before emitting it.
use reins_verus_kernel::append_decimal;
use std::io::{self, Read, Write};

fn main() -> io::Result<()> {
    let mut text = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        io::stdin().read_to_string(&mut text)?;
    }
    let mut bytes = Vec::new();
    for word in text.split_whitespace() {
        let n = word
            .parse::<i64>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        append_decimal(&mut bytes, n);
        bytes.push(b'\n');
    }
    io::stdout().write_all(&bytes)
}

#[test]
fn decimal_matches_rust_across_signs_prefixes_and_extremes() {
    let mut buf = Vec::with_capacity(32);
    for n in (i64::from(i16::MIN)..=i64::from(i16::MAX)).chain([i64::MIN, i64::MAX]) {
        buf.clear();
        buf.push(b'=');
        append_decimal(&mut buf, n);
        assert_eq!(buf, format!("={n}").as_bytes());
    }
}
