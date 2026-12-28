//! L3 Verus-proved vs. L3+ Zero-Check performance kernels demonstrating
//! Rattle-style proof-carrying bounds-check elimination on workloads where
//! LLVM alone cannot hoist data-dependent runtime checks:
//!
//! 1. [`VerifiedIndexMap`]: Indirect dictionary / table gather (`table[indices[i]]`).
//! 2. [`VerifiedCsrMatrix`]: Nested-indirect CSR Sparse Matrix-Vector Multiply
//!    (`y[r] = sum(values[k] * x[col_idx[k]])` over `row_ptr[r]..row_ptr[r+1]`).
//! 3. [`VerifiedSortedVec`]: Batch binary search (`lower_bound`) on sorted `u64` arrays.
//!
//! Every struct carries a Verus `#[verifier::type_invariant]` validated once at
//! construction (`new`), so every `pub fn` is 100% precondition-free (`check_api_safety`)
//! while this crate retains `unsafe_code = "forbid"`.

use reins_proved_ops::{
    ProvedBuf, proved_add, proved_assume, proved_select_unpredictable, proved_sub,
    slice_get_unchecked,
};
use vstd::prelude::*;

#[cfg(verus_only)]
use crate::spec_kernels::{
    spec_gather_sum, spec_is_lower_bound, spec_is_sorted, spec_spmv, spec_spmv_row,
};

verus! {

// ==============================================================================
// Kernel 1: Indirect Dictionary / Table Gather (`VerifiedIndexMap`)
// ==============================================================================

/// An index table whose elements are mathematically proved to lie strictly below
/// `bound`, validated once at construction (`VerifiedIndexMap::new`).
pub struct VerifiedIndexMap {
    indices: Vec<usize>,
    bound: usize,
}

impl VerifiedIndexMap {
    #[verifier::type_invariant]
    spec fn wf(self) -> bool {
        forall|i: int| 0 <= i < self.indices@.len() ==> self.indices@[i] < self.bound
    }

    pub closed spec fn spec_indices(&self) -> Seq<usize> {
        self.indices@
    }

    pub closed spec fn spec_bound(&self) -> nat {
        self.bound as nat
    }

    /// Validates once that every index in `indices` is strictly less than `bound`.
    pub fn new(indices: Vec<usize>, bound: usize) -> (res: Option<Self>)
        ensures
            match res {
                Some(m) => m.spec_indices() == indices@ && m.spec_bound() == bound as nat,
                None => true,
            },
    {
        let mut i: usize = 0;
        while i < indices.len()
            invariant
                0 <= i <= indices@.len(),
                forall|j: int| 0 <= j < i ==> indices@[j] < bound,
            decreases indices@.len() - i,
        {
            if indices[i] >= bound {
                return None;
            }
            i += 1;
        }
        Some(VerifiedIndexMap { indices, bound })
    }

    /// Returns the number of stored indices.
    pub fn len(&self) -> (n: usize)
        ensures
            n == self.spec_indices().len(),
    {
        self.indices.len()
    }

    /// Returns `true` if no indices are stored.
    pub fn is_empty(&self) -> (b: bool)
        ensures
            b == (self.spec_indices().len() == 0),
    {
        self.indices.is_empty()
    }

    /// L3 Safe-Checked baseline: Verus-proved equivalent to [`spec_gather_sum`],
    /// using standard Rust `table[idx]` indexing (LLVM cannot hoist the
    /// data-dependent bounds check on `table[idx]` out of the loop).
    pub fn gather_sum_checked(&self, table: &[u64]) -> (res: Option<u64>)
        ensures
            match res {
                Some(sum) => {
                    &&& table@.len() >= self.spec_bound()
                    &&& sum == spec_gather_sum(self.spec_indices(), table@, self.spec_indices().len())
                }
                None => table@.len() < self.spec_bound(),
            },
    {
        proof {
            use_type_invariant(self);
        }
        if table.len() < self.bound {
            return None;
        }
        let indices = self.indices.as_slice();
        let n = indices.len();
        let mut acc: u64 = 0;
        let mut i: usize = 0;
        while i < n
            invariant
                0 <= i <= n,
                n == indices@.len(),
                indices@ == self.indices@,
                table@.len() >= self.bound,
                forall|j: int| 0 <= j < indices@.len() ==> indices@[j] < self.bound,
                acc == spec_gather_sum(indices@, table@, i as nat),
            decreases n - i,
        {
            let idx = indices[i];
            let val = table[idx];
            acc = acc.wrapping_add(val);
            i += 1;
        }
        Some(acc)
    }

    /// L3+ Verus Proved Zero-Check gather: checks `table.len() >= self.bound` ONCE
    /// outside the loop, then executes the hot gather loop with **zero bounds checks**
    /// via `reins_proved_ops::slice_get_unchecked`, proved bit-identical to [`spec_gather_sum`].
    pub fn gather_sum_zero_check(&self, table: &[u64]) -> (res: Option<u64>)
        ensures
            match res {
                Some(sum) => {
                    &&& table@.len() >= self.spec_bound()
                    &&& sum == spec_gather_sum(self.spec_indices(), table@, self.spec_indices().len())
                }
                None => table@.len() < self.spec_bound(),
            },
    {
        proof {
            use_type_invariant(self);
        }
        if table.len() < self.bound {
            return None;
        }
        proved_assume(table.len() >= self.bound);
        let indices = self.indices.as_slice();
        let n = indices.len();
        let mut acc: u64 = 0;
        let mut i: usize = 0;
        while i < n
            invariant
                0 <= i <= n,
                n == indices@.len(),
                indices@ == self.indices@,
                table@.len() >= self.bound,
                forall|j: int| 0 <= j < indices@.len() ==> indices@[j] < self.bound,
                acc == spec_gather_sum(indices@, table@, i as nat),
            decreases n - i,
        {
            let idx = *slice_get_unchecked(indices, i);
            let val = *slice_get_unchecked(table, idx);
            acc = acc.wrapping_add(val);
            i = proved_add(i, 1);
        }
        Some(acc)
    }
}

// ==============================================================================
// Kernel 2: CSR Sparse Matrix-Vector Multiply (`VerifiedCsrMatrix`)
// ==============================================================================

/// A Compressed Sparse Row (CSR) matrix whose structural invariants
/// (`row_ptr` monotonicity & bounds, `col_idx[k] < num_cols`, equal `values`/`col_idx`
/// lengths) are mathematically locked in a Verus type invariant at construction.
pub struct VerifiedCsrMatrix {
    num_rows: usize,
    num_cols: usize,
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
    values: Vec<u64>,
}

impl VerifiedCsrMatrix {
    #[verifier::type_invariant]
    spec fn wf(self) -> bool {
        &&& self.row_ptr@.len() == self.num_rows + 1
        &&& self.col_idx@.len() == self.values@.len()
        &&& self.row_ptr@[0] == 0
        &&& (forall|r: int|
            0 <= r < self.num_rows ==> #[trigger] self.row_ptr@[r] <= self.row_ptr@[r + 1]
                && self.row_ptr@[r + 1] <= self.values@.len())
        &&& (forall|k: int| 0 <= k < self.col_idx@.len() ==> self.col_idx@[k] < self.num_cols)
    }

    pub closed spec fn spec_num_rows(&self) -> nat {
        self.num_rows as nat
    }

    pub closed spec fn spec_num_cols(&self) -> nat {
        self.num_cols as nat
    }

    pub closed spec fn spec_row_ptr(&self) -> Seq<usize> {
        self.row_ptr@
    }

    pub closed spec fn spec_col_idx(&self) -> Seq<usize> {
        self.col_idx@
    }

    pub closed spec fn spec_values(&self) -> Seq<u64> {
        self.values@
    }

    /// Validates all CSR invariants once at construction time.
    pub fn new(
        num_rows: usize,
        num_cols: usize,
        row_ptr: Vec<usize>,
        col_idx: Vec<usize>,
        values: Vec<u64>,
    ) -> (res: Option<Self>)
        ensures
            match res {
                Some(m) => {
                    &&& m.spec_num_rows() == num_rows as nat
                    &&& m.spec_num_cols() == num_cols as nat
                    &&& m.spec_row_ptr() == row_ptr@
                    &&& m.spec_col_idx() == col_idx@
                    &&& m.spec_values() == values@
                }
                None => true,
            },
    {
        if num_rows == usize::MAX || row_ptr.len() != num_rows + 1 {
            return None;
        }
        if col_idx.len() != values.len() {
            return None;
        }
        if row_ptr[0] != 0 {
            return None;
        }
        let nnz = values.len();
        let mut r: usize = 0;
        while r < num_rows
            invariant
                0 <= r <= num_rows,
                row_ptr@.len() == num_rows + 1,
                nnz == values@.len(),
                forall|j: int|
                    0 <= j < r ==> #[trigger] row_ptr@[j] <= row_ptr@[j + 1]
                        && row_ptr@[j + 1] <= nnz,
            decreases num_rows - r,
        {
            let lo = row_ptr[r];
            let hi = row_ptr[r + 1];
            if lo > hi || hi > nnz {
                return None;
            }
            r += 1;
        }
        let mut k: usize = 0;
        while k < col_idx.len()
            invariant
                0 <= k <= col_idx@.len(),
                forall|j: int| 0 <= j < k ==> col_idx@[j] < num_cols,
            decreases col_idx@.len() - k,
        {
            if col_idx[k] >= num_cols {
                return None;
            }
            k += 1;
        }
        Some(VerifiedCsrMatrix {
            num_rows,
            num_cols,
            row_ptr,
            col_idx,
            values,
        })
    }

    /// Returns the number of matrix rows.
    pub fn num_rows(&self) -> (n: usize)
        ensures
            n == self.spec_num_rows(),
    {
        self.num_rows
    }

    /// L3 Safe-Checked baseline CSR SpMV: Verus-proved equivalent to [`spec_spmv`],
    /// using standard Rust indexing (`row_ptr[r]`, `values[k]`, `col_idx[k]`, `x[col]`,
    /// `out.push(acc)`) where LLVM must retain per-entry bounds & capacity checks.
    pub fn spmv_checked(&self, x: &[u64]) -> (res: Option<Vec<u64>>)
        ensures
            match res {
                Some(y) => {
                    &&& x@.len() >= self.spec_num_cols()
                    &&& y@ =~= spec_spmv(
                        self.spec_row_ptr(),
                        self.spec_col_idx(),
                        self.spec_values(),
                        x@,
                        self.spec_num_rows(),
                    )
                }
                None => x@.len() < self.spec_num_cols(),
            },
    {
        proof {
            use_type_invariant(self);
        }
        if x.len() < self.num_cols {
            return None;
        }
        let row_ptr = self.row_ptr.as_slice();
        let col_idx = self.col_idx.as_slice();
        let values = self.values.as_slice();
        let mut out: Vec<u64> = Vec::with_capacity(self.num_rows);
        let mut r: usize = 0;

        while r < self.num_rows
            invariant
                0 <= r <= self.num_rows,
                row_ptr@ == self.row_ptr@,
                col_idx@ == self.col_idx@,
                values@ == self.values@,
                row_ptr@.len() == self.num_rows + 1,
                col_idx@.len() == values@.len(),
                x@.len() >= self.num_cols,
                forall|j: int|
                    0 <= j < self.num_rows ==> #[trigger] row_ptr@[j] <= row_ptr@[j + 1]
                        && row_ptr@[j + 1] <= values@.len(),
                forall|j: int| 0 <= j < col_idx@.len() ==> col_idx@[j] < self.num_cols,
                out@.len() == r,
                forall|j: int|
                    0 <= j < r ==> out@[j] == spec_spmv_row(
                        values@,
                        col_idx@,
                        x@,
                        row_ptr@[j] as nat,
                        row_ptr@[j + 1] as nat,
                    ),
            decreases self.num_rows - r,
        {
            let start = row_ptr[r];
            let end = row_ptr[r + 1];
            let mut acc: u64 = 0;
            let mut k: usize = start;
            while k < end
                invariant
                    start <= k <= end,
                    end <= values@.len(),
                    col_idx@.len() == values@.len(),
                    x@.len() >= self.num_cols,
                    forall|j: int| 0 <= j < col_idx@.len() ==> col_idx@[j] < self.num_cols,
                    acc == spec_spmv_row(values@, col_idx@, x@, start as nat, k as nat),
                decreases end - k,
            {
                let v = values[k];
                let col = col_idx[k];
                let xv = x[col];
                acc = acc.wrapping_add(v.wrapping_mul(xv));
                k += 1;
            }
            out.push(acc);
            r += 1;
        }

        Some(out)
    }

    /// L3+ Verus Proved Zero-Check CSR SpMV: validates `x.len() >= self.num_cols` ONCE,
    /// then executes both outer and inner loops with **zero bounds checks and zero `Vec`
    /// capacity checks** via `slice_get_unchecked` + `ProvedBuf<u64>`, proved bit-exact
    /// against [`spec_spmv`].
    pub fn spmv_zero_check(&self, x: &[u64]) -> (res: Option<Vec<u64>>)
        ensures
            match res {
                Some(y) => {
                    &&& x@.len() >= self.spec_num_cols()
                    &&& y@ =~= spec_spmv(
                        self.spec_row_ptr(),
                        self.spec_col_idx(),
                        self.spec_values(),
                        x@,
                        self.spec_num_rows(),
                    )
                }
                None => x@.len() < self.spec_num_cols(),
            },
    {
        proof {
            use_type_invariant(self);
        }
        if x.len() < self.num_cols {
            return None;
        }
        proved_assume(x.len() >= self.num_cols);
        let row_ptr = self.row_ptr.as_slice();
        let col_idx = self.col_idx.as_slice();
        let values = self.values.as_slice();
        let mut out: ProvedBuf<u64> = ProvedBuf::with_capacity(self.num_rows);
        let mut r: usize = 0;

        while r < self.num_rows
            invariant
                0 <= r <= self.num_rows,
                row_ptr@ == self.row_ptr@,
                col_idx@ == self.col_idx@,
                values@ == self.values@,
                row_ptr@.len() == self.num_rows + 1,
                col_idx@.len() == values@.len(),
                x@.len() >= self.num_cols,
                forall|j: int|
                    0 <= j < self.num_rows ==> #[trigger] row_ptr@[j] <= row_ptr@[j + 1]
                        && row_ptr@[j + 1] <= values@.len(),
                forall|j: int| 0 <= j < col_idx@.len() ==> col_idx@[j] < self.num_cols,
                out@.len() == r,
                out.spec_cap() >= self.num_rows,
                forall|j: int|
                    0 <= j < r ==> out@[j] == spec_spmv_row(
                        values@,
                        col_idx@,
                        x@,
                        row_ptr@[j] as nat,
                        row_ptr@[j + 1] as nat,
                    ),
            decreases self.num_rows - r,
        {
            let start = *slice_get_unchecked(row_ptr, r);
            let next_r = proved_add(r, 1);
            let end = *slice_get_unchecked(row_ptr, next_r);
            let mut acc: u64 = 0;
            let mut k: usize = start;
            while k < end
                invariant
                    start <= k <= end,
                    end <= values@.len(),
                    col_idx@.len() == values@.len(),
                    x@.len() >= self.num_cols,
                    forall|j: int| 0 <= j < col_idx@.len() ==> col_idx@[j] < self.num_cols,
                    acc == spec_spmv_row(values@, col_idx@, x@, start as nat, k as nat),
                decreases end - k,
            {
                let v = *slice_get_unchecked(values, k);
                let col = *slice_get_unchecked(col_idx, k);
                let xv = *slice_get_unchecked(x, col);
                acc = acc.wrapping_add(v.wrapping_mul(xv));
                k = proved_add(k, 1);
            }
            out.push_unchecked(acc);
            r = next_r;
        }

        Some(out.into_vec())
    }
}

// ==============================================================================
// Kernel 3: Sorted Batch Binary Search (`VerifiedSortedVec`)
// ==============================================================================

/// A sorted `Vec<u64>` whose monotonicity is proved once at construction and
/// carried as a Verus type invariant.
pub struct VerifiedSortedVec {
    data: Vec<u64>,
}

impl VerifiedSortedVec {
    #[verifier::type_invariant]
    spec fn wf(self) -> bool {
        spec_is_sorted(self.data@)
    }

    pub closed spec fn spec_data(&self) -> Seq<u64> {
        self.data@
    }

    /// Validates once that `data` is sorted in non-decreasing order.
    pub fn new(data: Vec<u64>) -> (res: Option<Self>)
        ensures
            match res {
                Some(s) => s.spec_data() == data@ && spec_is_sorted(s.spec_data()),
                None => true,
            },
    {
        if data.len() > 1 {
            let mut i: usize = 0;
            while i + 1 < data.len()
                invariant
                    0 <= i < data@.len(),
                    forall|a: int, b: int| 0 <= a <= b <= i ==> data@[a] <= data@[b],
                decreases data@.len() - 1 - i,
            {
                if data[i] > data[i + 1] {
                    return None;
                }
                i += 1;
            }
        }
        Some(VerifiedSortedVec { data })
    }

    /// L3 Safe-Checked batch binary search (`lower_bound`) for every target in `queries`.
    pub fn batch_lower_bound_checked(&self, queries: &[u64]) -> (out: Vec<usize>)
        ensures
            out@.len() == queries@.len(),
            forall|i: int|
                0 <= i < queries@.len() ==> spec_is_lower_bound(
                    self.spec_data(),
                    queries@[i],
                    #[trigger] out@[i] as nat,
                ),
    {
        proof {
            use_type_invariant(self);
        }
        let data = self.data.as_slice();
        let n = data.len();
        let mut out: Vec<usize> = Vec::with_capacity(queries.len());
        let mut qi: usize = 0;

        while qi < queries.len()
            invariant
                0 <= qi <= queries@.len(),
                data@ == self.data@,
                n == data@.len(),
                spec_is_sorted(data@),
                out@.len() == qi,
                forall|j: int|
                    0 <= j < qi ==> spec_is_lower_bound(
                        data@,
                        queries@[j],
                        #[trigger] out@[j] as nat,
                    ),
            decreases queries@.len() - qi,
        {
            let target = queries[qi];
            let mut lo: usize = 0;
            let mut hi: usize = n;
            while lo < hi
                invariant
                    0 <= lo <= hi <= n,
                    n == data@.len(),
                    spec_is_sorted(data@),
                    forall|k: int| 0 <= k < lo ==> data@[k] < target,
                    forall|k: int| hi <= k < n ==> data@[k] >= target,
                decreases hi - lo,
            {
                let mid = lo + (hi - lo) / 2;
                if data[mid] < target {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            out.push(lo);
            qi += 1;
        }
        out
    }

    /// L3 Safe-Checked **branchless (`cmov`)** batch binary search (`lower_bound`):
    /// uses identical branchless `cmov` logic as [`Self::batch_lower_bound_zero_check`]
    /// while keeping standard checked `data[mid]`, `queries[qi]`, and `Vec::push` so
    /// benchmarks can isolate pure bounds-check & capacity-check elimination.
    pub fn batch_lower_bound_branchless_checked(&self, queries: &[u64]) -> (out: Vec<usize>)
        ensures
            out@.len() == queries@.len(),
            forall|i: int|
                0 <= i < queries@.len() ==> spec_is_lower_bound(
                    self.spec_data(),
                    queries@[i],
                    #[trigger] out@[i] as nat,
                ),
    {
        proof {
            use_type_invariant(self);
        }
        let data = self.data.as_slice();
        let n = data.len();
        let mut out: Vec<usize> = Vec::with_capacity(queries.len());
        let mut qi: usize = 0;

        while qi < queries.len()
            invariant
                0 <= qi <= queries@.len(),
                data@ == self.data@,
                n == data@.len(),
                spec_is_sorted(data@),
                out@.len() == qi,
                forall|j: int|
                    0 <= j < qi ==> spec_is_lower_bound(
                        data@,
                        queries@[j],
                        #[trigger] out@[j] as nat,
                    ),
            decreases queries@.len() - qi,
        {
            let target = queries[qi];
            let mut base: usize = 0;
            let mut size: usize = n;
            while size > 1
                invariant
                    0 <= base <= base + size <= n,
                    n == data@.len(),
                    spec_is_sorted(data@),
                    forall|k: int| 0 <= k < base ==> data@[k] < target,
                    forall|k: int| base + size <= k < n ==> data@[k] >= target,
                decreases size,
            {
                let half = size / 2;
                let mid = base + half;
                let val = data[mid];
                base = proved_select_unpredictable(val < target, mid, base);
                size -= half;
            }
            if size == 1 && data[base] < target {
                base += 1;
            }
            out.push(base);
            qi += 1;
        }
        out
    }

    /// Compute four independent lower bounds in parallel within one thread.
    /// Each lane narrows the same search width around a different base.
    /// Output order and the first equal position are preserved for duplicates.
    pub fn batch_lower_bound_zero_check(&self, queries: &[u64]) -> (out: Vec<usize>)
        ensures
            out@.len() == queries@.len(),
            forall|i: int|
                0 <= i < queries@.len() ==> spec_is_lower_bound(
                    self.spec_data(),
                    queries@[i],
                    #[trigger] out@[i] as nat,
                ),
    {
        proof {
            use_type_invariant(self);
        }
        let data = self.data.as_slice();
        let n = data.len();
        let qlen = queries.len();
        let mut out: ProvedBuf<usize> = ProvedBuf::with_capacity(qlen);
        let mut qi: usize = 0;

        while qlen - qi >= 4
            invariant
                0 <= qi <= qlen,
                qlen == queries@.len(),
                data@ == self.data@,
                n == data@.len(),
                spec_is_sorted(data@),
                out@.len() == qi,
                out.spec_cap() >= qlen,
                forall|j: int|
                    0 <= j < qi ==> spec_is_lower_bound(
                        data@,
                        queries@[j],
                        #[trigger] out@[j] as nat,
                    ),
            decreases qlen - qi,
        {
            // Interleave independent probes so the CPU can overlap cache misses.
            let mut bases = [0usize; 4];
            let mut size = n;
            while size > 1
                invariant
                    qi + 4 <= qlen,
                    qlen == queries@.len(),
                    n == data@.len(),
                    spec_is_sorted(data@),
                    forall|j: int| 0 <= j < 4 ==> {
                        let base = (#[trigger] bases@[j]) as int;
                        &&& base + size <= n
                        &&& forall|k: int| 0 <= k < base ==> data@[k] < queries@[qi + j]
                        &&& forall|k: int| base + size <= k < n ==> data@[k] >= queries@[qi + j]
                    },
                decreases size,
            {
                let half = size / 2;
                let mut lane: usize = 0;
                while lane < 4
                    invariant
                        qi + 4 <= qlen,
                        qlen == queries@.len(),
                        n == data@.len(),
                        spec_is_sorted(data@),
                        lane <= 4,
                        size > 1,
                        half == size / 2,
                        forall|j: int| 0 <= j < 4 ==> {
                            let base = (#[trigger] bases@[j]) as int;
                            let width = if j < lane { size - half } else { size as int };
                            &&& base + width <= n
                            &&& forall|k: int| 0 <= k < base ==> data@[k] < queries@[qi + j]
                            &&& forall|k: int| base + width <= k < n ==> data@[k] >= queries@[qi + j]
                        },
                    decreases 4 - lane,
                {
                    let base = bases[lane];
                    let mid = base + half;
                    let target = queries[qi + lane];
                    bases[lane] = proved_select_unpredictable(data[mid] < target, mid, base);
                    lane += 1;
                }
                size -= half;
            }
            let mut lane: usize = 0;
            while lane < 4
                invariant
                    qi + 4 <= qlen,
                    qlen == queries@.len(),
                    n == data@.len(),
                    spec_is_sorted(data@),
                    size <= 1,
                    lane <= 4,
                    out@.len() == qi + lane,
                    out.spec_cap() >= qlen,
                    forall|j: int| 0 <= j < 4 ==> {
                        let base = (#[trigger] bases@[j]) as int;
                        &&& base + size <= n
                        &&& forall|k: int| 0 <= k < base ==> data@[k] < queries@[qi + j]
                        &&& forall|k: int| base + size <= k < n ==> data@[k] >= queries@[qi + j]
                    },
                    forall|j: int| 0 <= j < qi + lane ==> spec_is_lower_bound(
                        data@, queries@[j], #[trigger] out@[j] as nat,
                    ),
                decreases 4 - lane,
            {
                let mut base = bases[lane];
                if size == 1 && data[base] < queries[qi + lane] {
                    base += 1;
                }
                out.push_unchecked(base);
                lane += 1;
            }
            qi += 4;
        }

        // Scalar tail for short batches and the last one to three queries.
        while qi < qlen
            invariant
                0 <= qi <= qlen,
                qlen == queries@.len(),
                data@ == self.data@,
                n == data@.len(),
                spec_is_sorted(data@),
                out@.len() == qi,
                out.spec_cap() >= qlen,
                forall|j: int|
                    0 <= j < qi ==> spec_is_lower_bound(
                        data@,
                        queries@[j],
                        #[trigger] out@[j] as nat,
                    ),
            decreases qlen - qi,
        {
            let target = *slice_get_unchecked(queries, qi);
            let mut base: usize = 0;
            let mut size: usize = n;
            while size > 1
                invariant
                    0 <= base <= base + size <= n,
                    n == data@.len(),
                    spec_is_sorted(data@),
                    forall|k: int| 0 <= k < base ==> data@[k] < target,
                    forall|k: int| base + size <= k < n ==> data@[k] >= target,
                decreases size,
            {
                let half = size / 2;
                let mid = proved_add(base, half);
                let val = *slice_get_unchecked(data, mid);
                base = proved_select_unpredictable(val < target, mid, base);
                size = proved_sub(size, half);
            }
            if size == 1 && *slice_get_unchecked(data, base) < target {
                base = proved_add(base, 1);
            }
            out.push_unchecked(base);
            qi = proved_add(qi, 1);
        }
        out.into_vec()
    }
}

} // verus!
