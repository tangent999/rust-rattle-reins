# Idiomatic Fix Cheat Sheet for `forbid` Lints

Every lint in `[lints]` / `[workspace.lints]` is set to `forbid` so AI agents cannot silence them with `#[allow(...)]`.

| Forbidden Pattern | Idiomatic Governed Replacement | Why |
|---|---|---|
| `slice[i]` | `slice.get(i)` + `if let Some(&v) = ...` or `?` | Eliminates out-of-bounds panic |
| `slice[a..b]` | `slice.get(a..b)` or `slice.split_at_checked(mid)` | Explicit bounds handling, LLVM-friendly |
| `for i in 0..slice.len() { slice[i] }` | `for &x in slice` or `for chunk in slice.chunks_exact(8)` | Zero bounds checks AND better auto-vectorization |
| `a + b`, `a - b`, `a * b` | `a.checked_add(b)` / `a.saturating_add(b)` / `a.wrapping_add(b)` | Makes overflow semantics explicit at compile time |
| `a / b`, `a % b` | `a.checked_div(b)` / `a.checked_rem(b)` | Prevents divide-by-zero & `MIN / -1` panics |
| `x as u8` / `n as u32` (narrowing) | `u8::try_from(x)` / `u32::try_from(n)` | Prevents silent C-style truncation |
| `x as usize` (widening from `u8`/`u16`) | `usize::from(x)` | Lossless across 32-bit and 64-bit targets |
| `u as i64` / `i as usize` (sign change) | `i64::try_from(u)` / `usize::try_from(i)` | Prevents negative-to-huge wraparound bugs |
| `opt.unwrap()` / `res.expect(...)` | `?`, `let Some(v) = opt else { ... }`, `unwrap_or(...)`, `ok_or(...)?` | Forces explicit error/empty propagation |
| `x == y` on `f32`/`f64` | `(x - y).abs() <= eps` or `x.to_bits() == y.to_bits()` | Prevents NaN / rounding-error surprises |
| `panic!("impossible")` | Return `Result<T, E>` or encode state via typestate / newtypes | Makes invalid states unrepresentable |
| `todo!()` / `unimplemented!()` / `dbg!()` | Complete implementation; use tests instead of `dbg!` | No unfinished stubs left in codebase |

## Extracting Bytes Without Casts or Indexing

To extract bytes from a `u32`/`u64` without `as u8` or `[0]` indexing:
```rust
let [top, ..] = word.to_be_bytes();
let [low, ..] = word.to_le_bytes();
```
Pattern destructuring on fixed-size arrays has zero indexing, zero casts, and compiles to a single register move/shift on x86-64 and ARM64.
