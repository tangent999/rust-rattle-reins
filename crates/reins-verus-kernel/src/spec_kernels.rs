//! **PROTECTED VERUS SPECIFICATION (`spec_*.rs`)**
//!
//! Pure mathematical specifications for the L3/L3+ performance-kernel benchmark
//! suite (indirect dictionary gather, CSR sparse matrix-vector multiply, and
//! sorted batch binary search). Protected by `reins.lock` (v3) and
//! `.github/CODEOWNERS`.

use vstd::prelude::*;

verus! {

/// Mathematical specification of indirect table gather sum over `indices[0..n]`.
pub open spec fn spec_gather_sum(indices: Seq<usize>, table: Seq<u64>, n: nat) -> u64
    recommends
        n <= indices.len(),
    decreases n,
{
    if n == 0 {
        0u64
    } else {
        let prev = spec_gather_sum(indices, table, (n - 1) as nat);
        let idx = indices[(n - 1) as int] as int;
        let val = if 0 <= idx < table.len() {
            table[idx]
        } else {
            0u64
        };
        prev.wrapping_add(val)
    }
}

/// Mathematical specification of one CSR sparse matrix row dot product
/// over nonzero entries `k in start..end`.
pub open spec fn spec_spmv_row(
    values: Seq<u64>,
    col_idx: Seq<usize>,
    x: Seq<u64>,
    start: nat,
    end: nat,
) -> u64
    recommends
        start <= end <= values.len(),
        values.len() == col_idx.len(),
    decreases end - start,
{
    if end <= start {
        0u64
    } else {
        let prev = spec_spmv_row(values, col_idx, x, start, (end - 1) as nat);
        let k = (end - 1) as int;
        let col = col_idx[k] as int;
        let xv = if 0 <= col < x.len() { x[col] } else { 0u64 };
        prev.wrapping_add(values[k].wrapping_mul(xv))
    }
}

/// Mathematical specification of full CSR sparse matrix-vector multiplication.
pub open spec fn spec_spmv(
    row_ptr: Seq<usize>,
    col_idx: Seq<usize>,
    values: Seq<u64>,
    x: Seq<u64>,
    num_rows: nat,
) -> Seq<u64>
    recommends
        row_ptr.len() == num_rows + 1,
{
    Seq::new(
        num_rows,
        |r: int| spec_spmv_row(values, col_idx, x, row_ptr[r] as nat, row_ptr[r + 1] as nat),
    )
}

/// Predicate asserting that a `u64` sequence is non-decreasing (sorted).
pub open spec fn spec_is_sorted(data: Seq<u64>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < data.len() ==> data[i] <= data[j]
}

/// Exact specification of `lower_bound(data, target)`: the smallest index `idx`
/// in `0..=data.len()` such that every element before `idx` is `< target` and
/// every element from `idx` onward is `>= target`.
pub open spec fn spec_is_lower_bound(data: Seq<u64>, target: u64, idx: nat) -> bool {
    &&& idx <= data.len()
    &&& (forall|k: int| 0 <= k < idx ==> data[k] < target)
    &&& (forall|k: int| idx <= k < data.len() ==> data[k] >= target)
}

} // verus!
