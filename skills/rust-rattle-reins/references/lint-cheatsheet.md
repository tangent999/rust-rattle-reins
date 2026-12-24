# Idiomatic Fix Cheat Sheet for `forbid` Lints

Every lint in `[workspace.lints]` is set to `forbid` so AI agents cannot silence them with `#[allow(...)]`. Use these idiomatic, zero-panic, zero-`unsafe` patterns instead.

| Forbidden Pattern | Idiomatic Governed Replacement | Why |
|---|---|---|
| `slice[i]` | `slice.get(i)` + `if let Some(&v) = ...` or `?` | Eliminates out-of-bounds panic |
| `slice[a..b]` | `slice.get(a..b)` or `slice.split_at_checked(mid)` | Explicit bounds handling, LLVM-friendly |
| `for i in 0..slice.len() { slice[i] }` | `for &x in slice` or `for chunk in slice.chunks_exact(8)` | Zero bounds checks AND better auto-vectorization |
| `slice[0]` on guaranteed non-empty | Accept `NonEmptySlice<'_, T>` and call `s.head()` | Validates once at boundary, zero checks inside |
| `a + b`, `a - b`, `a * b` | `a.checked_add(b)` / `a.saturating_add(b)` / `a.wrapping_add(b)` | Makes overflow semantics explicit at compile time |
| `a / b`, `a % b` | `a.checked_div(b)` / `a.checked_rem(b)` | Prevents divide-by-zero & `MIN / -1` panics |
| `x as u8` / `n as u32` (narrowing) | `u8::try_from(x)` / `u32::try_from(n)` | Prevents silent C-style truncation |
| `x as usize` (widening from `u8`/`u16`) | `usize::from(x)` | Lossless, guaranteed across 32-bit and 64-bit targets |
| `u as i64` / `i as usize` (sign change) | `i64::try_from(u)` / `usize::try_from(i)` | Prevents negative-to-huge wraparound bugs |
| `opt.unwrap()` / `res.expect(...)` | `?`, `let Some(v) = opt else { ... }`, `unwrap_or(...)`, `ok_or(...)?` | Forces explicit error/empty propagation |
| `x == y` on `f32`/`f64` | `(x - y).abs() <= eps` or `x.to_bits() == y.to_bits()` | Prevents NaN / rounding-error surprises |
| `panic!("impossible")` | Return `Result<T, E>` or encode state via typestate / `NonEmptySlice` / `BoundedUsize` | Makes invalid states unrepresentable |
| `todo!()` / `unimplemented!()` / `dbg!()` | Complete implementation; use structured tests instead of `dbg!` | No unfinished stubs left in codebase |

## Quick Note on Bit-Extraction Casts

When intentionally taking the lowest byte of a hash/word (e.g. `(mixed >> 24)` where the value is already in `0..=255`), prefer:
- `u8::try_from((mixed >> 24) & 0xFF).unwrap_or(0)` or `mixed.to_be_bytes()[0]` -> wait, remember `indexing_slicing = "forbid"`, so use:
  - `let [top, ..] = mixed.to_be_bytes();` (pattern destructuring on fixed-size arrays has **zero indexing**, **zero casts**, and compiles to a single shift/extract instruction on x86-64 and ARM64!)
