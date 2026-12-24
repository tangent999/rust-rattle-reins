# Idiomatic Fix Cheat Sheet for `forbid` Lints

Every lint in `[lints]` / `[workspace.lints]` is set to `forbid` so AI agents cannot silence them with `#[allow(...)]`. Use these idiomatic, zero-panic, zero-`unsafe` patterns instead.

> **Note on Tests**: `clippy.toml` enables `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`, and `allow-indexing-slicing-in-tests` so test code fails **loudly** on unexpected `None`/`Err` instead of silently skipping assertions inside `if let Some(...)`.

| Forbidden Pattern | Idiomatic Governed Replacement | Why |
|---|---|---|
| `slice[i]` | `slice.get(i)` + `if let Some(&v) = ...` or `?` | Eliminates out-of-bounds panic |
| `slice[a..b]` / `&str[a..b]` | `slice.get(a..b)` / `str.get(a..b)` / `split_at_checked(mid)` | Eliminates OOB & UTF-8 char-boundary panics |
| `for i in 0..slice.len() { slice[i] }` | `for &x in slice` or `let (chunks, rem) = slice.as_chunks::<8>();` | Zero bounds checks AND better auto-vectorization (Rust 1.88+) |
| `slice[0]` on guaranteed non-empty | Accept `NonEmptySlice<'_, T>` and call `s.head()` | Validates once at boundary, zero checks inside |
| `a + b`, `a - b`, `a * b` | `a.checked_add(b)` / `a.saturating_add(b)` / `a.wrapping_add(b)` | Makes overflow semantics explicit at compile time |
| `a / b`, `a % b` | `a.checked_div(b)` / `a.checked_rem(b)` | Prevents divide-by-zero & `MIN / -1` panics |
| `x as u8` / `n as u32` (narrowing) | `u8::try_from(x)` / `u32::try_from(n)` | Prevents silent C-style truncation |
| `x as usize` / `b as u32` (widening) | `usize::from(x)` / `u32::from(b)` | Satisfies `cast_lossless = "forbid"`, lossless across 32/64-bit |
| `u as i64` / `i as usize` (sign change) | `i64::try_from(u)` / `usize::try_from(i)` | Prevents negative-to-huge wraparound bugs |
| `opt.unwrap()` / `res.expect(...)` / `slice.get(i).unwrap()` | `?`, `let Some(v) = opt else { ... }`, `unwrap_or(...)`, `ok_or(...)?` | Forces explicit error/empty propagation |
| `let _ = fallible_fn();` (`Result` / `#[must_use]`) | Propagate with `?`, handle with `if let Err(e) = ...`, or log explicitly | Blocks silent error swallowing (`let_underscore_must_use`) |
| `let _ = map.insert(k, v);` (untyped discard) | `let _: Option<V> = map.insert(k, v);` | Forces ignored `Option`/value type to stay visible (`let_underscore_untyped`) |
| `panic!(...)` / `unreachable!()` / `process::exit()` / `process::abort()` | Return `Result<T, E>` or `ExitCode` or encode invariants via typestate | Eliminates abrupt crashes & makes invalid states unrepresentable |
| `std::mem::forget(x)` | Let RAII drop normally or manage ownership explicitly | Prevents resource leaks (`mem_forget = "forbid"`) |
| `[0u8; 1_000_000]` on stack | Allocate on heap via `vec![0u8; 1_000_000]` | Prevents stack overflow (`large_stack_arrays = "forbid"`) |
| `x == y` on `f32`/`f64` | `(x - y).abs() <= eps` or `x.to_bits() == y.to_bits()` | Prevents NaN / rounding-error surprises |
| `#[allow(...)]` / `#[expect(...)]` / `todo!()` / `dbg!()` | Fix the underlying diagnostic; never silence lints or leave stubs | Enforced by both `allow_attributes = "forbid"` and `syn` AST audit |

## Extracting Bytes Without Casts or Indexing

To extract bytes from a `u32`/`u64` without `as u8` or `[0]` indexing:
```rust
let [top, ..] = word.to_be_bytes();
let [low, ..] = word.to_le_bytes();
```
Pattern destructuring on fixed-size arrays has **zero indexing**, **zero casts**, and compiles to a single register move/shift on x86-64 and ARM64.
