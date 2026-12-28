//! Sample consumer of the verified kernel. Validate the entire input before emitting it.
use reins_verus_kernel::append_decimal_line;
use std::io::{self, Read, Write};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let output =
        if args.next_if(|s| s == "--output").is_some() {
            Some(args.next().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Missing output path")
            })?)
        } else {
            None
        };
    let mut text = args.collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        io::stdin().read_to_string(&mut text)?;
    }
    // One LF per number replaces at least one separator, except the final
    // LF. Reserve that byte too, even when the input has no trailing space.
    let mut bytes = Vec::with_capacity(text.len().saturating_add(1));
    for word in text.split_whitespace() {
        let n = word
            .parse::<i64>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        append_decimal_line(&mut bytes, n);
    }
    match output {
        Some(path) => std::fs::write(path, bytes),
        None => io::stdout().write_all(&bytes),
    }
}

#[test]
fn decimal_matches_rust_across_signs_prefixes_and_extremes() {
    use reins_verus_kernel::append_decimal;
    let mut buf = Vec::with_capacity(32);
    for n in (i64::from(i16::MIN)..=i64::from(i16::MAX)).chain([i64::MIN, i64::MAX]) {
        buf.clear();
        buf.push(b'=');
        append_decimal(&mut buf, n);
        assert_eq!(buf, format!("={n}").as_bytes());
    }
}
