//! **Metric 2: Multi-Round Release Throughput & L3+ Proved Zero-Check Benchmark Suite**
//!
//! Zero-token, 100% reproducible, multi-round statistical performance suite
//! (warmup + 11 independent timed rounds reporting median and min..max range):
//!
//! - **Part A (LZ-Style Codec — 2 MiB × 3 Workloads)**:
//!   `L0/L1 Oracle` vs `L2 Safe Fast` vs `L3 Verus Checked` vs `L3+ Verus Proved Zero-Check`
//!   (both encoding and decoding).
//! - **Part B (Indirect Dictionary Gather — 4M Lookups)**:
//!   `L0 Safe (.get)` vs `L3 Verus Checked (table[idx])` vs `L3+ Verus Proved Zero-Check`
//!   across L1-resident (4K entries) and L2/LLC-resident (64K entries) tables.
//! - **Part C (CSR Sparse Matrix-Vector Multiply — ~1.05M Nonzeros)**:
//!   `L0 Safe (.get)` vs `L3 Verus Checked` vs `L3+ Verus Proved Zero-Check`.
//! - **Part D (Sorted Batch Binary Search — 65,536 sorted u64 × 250,000 queries)**:
//!   `L0 Safe (.get + checked_sub)` vs `L3 Verus Checked` vs `L3+ Verus Proved Zero-Check`.
//! - **Part E (Zero-Overhead L2 Contract Macro Proof)**:
//!   Identical tight loop with vs without `#[reins::requires]` / `invariant!` / `#[reins::ensures]`.

use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use reins_contracts::invariant;
use reins_contracts::reins;
use reins_demo::fast_codec::{decode_fast, encode_fast};
use reins_demo::spec_oracle::{DEFAULT_MAX_OUTPUT, decode_oracle};
use reins_metrics::SplitMix64;
use reins_verus_kernel::{
    VerifiedCsrMatrix, VerifiedIndexMap, VerifiedSortedVec, decode_verified, decode_zero_check,
    encode_verified, encode_zero_check,
};

const DATASET_BYTES: usize = 2 * 1024 * 1024; // 2 MiB per codec workload
const ROUNDS: usize = 11; // Odd count for exact median across independent rounds

#[derive(Debug, Clone, Copy)]
struct RoundStats {
    median: f64,
    min: f64,
    max: f64,
}

/// Runs `warmup` unmeasured iterations followed by `ROUNDS` independent timed
/// rounds, returning median, min, and max throughput (units/sec).
fn bench_rounds<F>(rounds: usize, units_per_round: f64, mut f: F) -> RoundStats
where
    F: FnMut(),
{
    // Warmup to stabilize CPU frequency, branch predictors, and caches.
    f();
    f();

    let mut samples = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let t0 = Instant::now();
        f();
        let secs = t0.elapsed().as_secs_f64();
        let rate = if secs > 0.0 {
            units_per_round / secs
        } else {
            0.0
        };
        samples.push(rate);
    }

    samples.sort_by(f64::total_cmp);
    let min = samples.first().copied().unwrap_or(0.0);
    let max = samples.last().copied().unwrap_or(0.0);
    let mid = samples.len().wrapping_shr(1);
    let median = samples.get(mid).copied().unwrap_or(0.0);
    RoundStats { median, min, max }
}

fn make_rle_heavy(len: usize) -> Vec<u8> {
    let mut rng = SplitMix64::new(0x1111_2222_3333_4444);
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let byte = rng.next_byte() & 0x07;
        let run = usize::from(rng.next_byte() & 0x3F).saturating_add(16);
        let take = run.min(len.saturating_sub(out.len()));
        out.resize(out.len().saturating_add(take), byte);
    }
    out
}

fn make_structured_text(len: usize) -> Vec<u8> {
    const TOKENS: &[&[u8]] = &[
        b"{\"level\":\"INFO\",\"service\":\"reins-gateway\",\"latency_us\":",
        b"142,\"status\":\"ok\",\"region\":\"us-east-1\"}\n",
        b"{\"level\":\"WARN\",\"service\":\"reins-worker\",\"latency_us\":",
        b"895,\"status\":\"retry\",\"region\":\"eu-west-1\"}\n",
        b"{\"level\":\"INFO\",\"service\":\"reins-codec\",\"bytes_in\":",
        b"4096,\"bytes_out\":1024,\"verified\":true}\n",
    ];
    let mut rng = SplitMix64::new(0x5555_6666_7777_8888);
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let idx = usize::from(rng.next_byte())
            .checked_rem(TOKENS.len())
            .unwrap_or(0);
        if let Some(&tok) = TOKENS.get(idx) {
            let take = tok.len().min(len.saturating_sub(out.len()));
            if let Some(slice) = tok.get(..take) {
                out.extend_from_slice(slice);
            }
        }
    }
    out
}

fn make_high_entropy(len: usize) -> Vec<u8> {
    let mut rng = SplitMix64::new(0x9999_AAAA_BBBB_CCCC);
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(rng.next_byte());
    }
    out
}

/// L0 Safe (`forbid(indexing_slicing, arithmetic_side_effects)`) indirect gather baseline.
#[inline(never)]
fn gather_sum_l0_safe(indices: &[usize], table: &[u64]) -> Option<u64> {
    let mut acc: u64 = 0;
    for &idx in indices {
        let &val = table.get(idx)?;
        acc = acc.wrapping_add(val);
    }
    Some(acc)
}

/// L0 Safe (`forbid(indexing_slicing, arithmetic_side_effects)`) CSR SpMV baseline.
#[inline(never)]
fn spmv_l0_safe(
    num_rows: usize,
    row_ptr: &[usize],
    col_idx: &[usize],
    values: &[u64],
    x: &[u64],
) -> Option<Vec<u64>> {
    let mut out = Vec::with_capacity(num_rows);
    for r in 0..num_rows {
        let &start = row_ptr.get(r)?;
        let &end = row_ptr.get(r.checked_add(1)?)?;
        let mut acc: u64 = 0;
        for k in start..end {
            let &v = values.get(k)?;
            let &col = col_idx.get(k)?;
            let &xv = x.get(col)?;
            acc = acc.wrapping_add(v.wrapping_mul(xv));
        }
        out.push(acc);
    }
    Some(out)
}

/// L0 Safe (`forbid(indexing_slicing, arithmetic_side_effects)`) batch binary search baseline.
#[inline(never)]
fn batch_lower_bound_l0_safe(data: &[u64], queries: &[u64]) -> Vec<usize> {
    let mut out = Vec::with_capacity(queries.len());
    for &target in queries {
        let mut lo: usize = 0;
        let mut hi: usize = data.len();
        while lo < hi {
            let mid = lo.saturating_add(hi.saturating_sub(lo).wrapping_shr(1));
            if let Some(&v) = data.get(mid)
                && v < target
            {
                lo = mid.saturating_add(1);
            } else {
                hi = mid;
            }
        }
        out.push(lo);
    }
    out
}

#[inline(never)]
fn run_decode_verified(
    stream: &[u8],
    cap: usize,
) -> Result<Vec<u8>, reins_verus_kernel::DecodeError> {
    decode_verified(stream, cap)
}

#[inline(never)]
fn run_decode_zero_check(
    stream: &[u8],
    cap: usize,
) -> Result<Vec<u8>, reins_verus_kernel::DecodeError> {
    decode_zero_check(stream, cap)
}

#[inline(never)]
fn run_encode_verified(input: &[u8]) -> Vec<u8> {
    encode_verified(input)
}

#[inline(never)]
fn run_encode_zero_check(input: &[u8]) -> Vec<u8> {
    encode_zero_check(input)
}

#[inline(never)]
fn run_gather_checked(map: &VerifiedIndexMap, table: &[u64]) -> Option<u64> {
    map.gather_sum_checked(table)
}

#[inline(never)]
fn run_gather_zero_check(map: &VerifiedIndexMap, table: &[u64]) -> Option<u64> {
    map.gather_sum_zero_check(table)
}

#[inline(never)]
fn run_spmv_checked(csr: &VerifiedCsrMatrix, x: &[u64]) -> Option<Vec<u64>> {
    csr.spmv_checked(x)
}

#[inline(never)]
fn run_spmv_zero_check(csr: &VerifiedCsrMatrix, x: &[u64]) -> Option<Vec<u64>> {
    csr.spmv_zero_check(x)
}

#[inline(never)]
fn run_bsearch_checked(sorted: &VerifiedSortedVec, queries: &[u64]) -> Vec<usize> {
    sorted.batch_lower_bound_checked(queries)
}

#[inline(never)]
fn run_bsearch_branchless_checked(sorted: &VerifiedSortedVec, queries: &[u64]) -> Vec<usize> {
    sorted.batch_lower_bound_branchless_checked(queries)
}

#[inline(never)]
fn run_bsearch_zero_check(sorted: &VerifiedSortedVec, queries: &[u64]) -> Vec<usize> {
    sorted.batch_lower_bound_zero_check(queries)
}

/// Hot accumulation kernel WITH `#[reins::requires]`, `invariant!`, and `#[reins::ensures]`.
#[inline(never)]
#[reins::requires(!data.is_empty())]
#[reins::ensures(|_ret| !data.is_empty())]
fn sum_with_contracts(data: &[u8]) -> u64 {
    let mut acc: u64 = 0;
    let mut processed: usize = 0;

    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        for &b in chunk {
            acc = acc.wrapping_mul(31).wrapping_add(u64::from(b));
        }
        processed = processed.saturating_add(8);
        invariant!(processed <= data.len());
    }
    for &b in remainder {
        acc = acc.wrapping_mul(31).wrapping_add(u64::from(b));
        processed = processed.saturating_add(1);
    }

    invariant!(processed == data.len());
    acc
}

/// Identical hot accumulation kernel WITHOUT any contract macros.
#[inline(never)]
fn sum_raw_no_contracts(data: &[u8]) -> u64 {
    let mut acc: u64 = 0;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        for &b in chunk {
            acc = acc.wrapping_mul(31).wrapping_add(u64::from(b));
        }
    }
    for &b in remainder {
        acc = acc.wrapping_mul(31).wrapping_add(u64::from(b));
    }
    acc
}

fn ratio(num: f64, den: f64) -> f64 {
    if den > 0.0 { num / den } else { 0.0 }
}

fn run() -> Result<(), String> {
    println!(
        "============================================================================================================"
    );
    println!(
        "  METRIC 2: MULTI-ROUND RELEASE THROUGHPUT ({ROUNDS} ROUNDS, MEDIAN) & L3+ GUARDED PRIMITIVES BENCHMARK"
    );
    println!(
        "============================================================================================================"
    );

    if cfg!(debug_assertions) {
        println!(
            "WARNING: Running in DEBUG mode! For accurate numbers run with `--release` (e.g. `cargo reins metrics`).\n"
        );
    }

    // --------------------------------------------------------------------------
    // Part A: LZ-Style Codec (2 MiB × 3 workloads, 5 iters/round × 11 rounds)
    // --------------------------------------------------------------------------
    let workloads: &[(&str, Vec<u8>)] = &[
        ("RLE-Heavy Binary (2 MiB)", make_rle_heavy(DATASET_BYTES)),
        (
            "Structured JSON Logs (2 MiB)",
            make_structured_text(DATASET_BYTES),
        ),
        (
            "High-Entropy Random (2 MiB)",
            make_high_entropy(DATASET_BYTES),
        ),
    ];

    let codec_iters: usize = 6;
    let codec_mib_per_round =
        (DATASET_BYTES.saturating_mul(codec_iters) as f64) / (1024.0 * 1024.0);

    println!(
        "Part A1: LZ Encoder Throughput (Median MB/s over {ROUNDS} rounds × {codec_iters} iters; unsafe_code = forbid in kernel)"
    );
    println!(
        "{:<28} | {:>6} | {:>10} | {:>10} | {:>11} | {:>19} | {:>8} | {:>8}",
        "Workload",
        "Ratio",
        "L2 Fast",
        "L3 Verus",
        "L3+ Guarded",
        "L3+ [min..max]",
        "L3+/L3",
        "L3+/L2"
    );
    println!(
        "{:-<28}-+-{:-<6}-+-{:-<10}-+-{:-<10}-+-{:-<11}-+-{:-<19}-+-{:-<8}-+-{:-<8}",
        "", "", "", "", "", "", "", ""
    );

    let mut encoded_streams = Vec::with_capacity(workloads.len());

    for (name, data) in workloads {
        let enc_l2 = encode_fast(data);
        let enc_l3 = run_encode_verified(data);
        let enc_zc = run_encode_zero_check(data);
        let dec_orac = decode_oracle(&enc_l2, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("Oracle decode failed on {name}: {e:?}"))?;
        let dec_l3 = run_decode_verified(&enc_l3, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("L3 decode failed on {name}: {e:?}"))?;
        let dec_zc = run_decode_zero_check(&enc_zc, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("L3+ decode failed on {name}: {e:?}"))?;
        if dec_orac != *data || dec_l3 != *data || dec_zc != *data {
            return Err(format!("Codec round-trip equivalence mismatch on {name}!"));
        }

        let s_l2 = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let enc = encode_fast(black_box(data));
                black_box(enc);
            }
        });
        let s_l3 = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let enc = run_encode_verified(black_box(data));
                black_box(enc);
            }
        });
        let s_zc = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let enc = run_encode_zero_check(black_box(data));
                black_box(enc);
            }
        });

        let comp_ratio = (enc_zc.len() as f64) / (data.len() as f64) * 100.0;
        println!(
            "{:<28} | {:>5.1}% | {:>5.0} MB/s | {:>5.0} MB/s | {:>6.0} MB/s | [{:>6.0}..{:>6.0}] MB/s | {:>7.2}x | {:>7.2}x",
            name,
            comp_ratio,
            s_l2.median,
            s_l3.median,
            s_zc.median,
            s_zc.min,
            s_zc.max,
            ratio(s_zc.median, s_l3.median),
            ratio(s_zc.median, s_l2.median),
        );
        encoded_streams.push((*name, enc_l2));
    }

    println!(
        "\nPart A2: LZ Decoder Throughput (Median MB/s over {ROUNDS} rounds × {codec_iters} iters; same encoded stream)"
    );
    println!(
        "{:<28} | {:>10} | {:>10} | {:>10} | {:>11} | {:>19} | {:>8} | {:>8}",
        "Workload",
        "Oracle",
        "L2 Fast",
        "L3 Verus",
        "L3+ Guarded",
        "L3+ [min..max]",
        "L3+/L3",
        "L3+/Orac"
    );
    println!(
        "{:-<28}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<11}-+-{:-<19}-+-{:-<8}-+-{:-<8}",
        "", "", "", "", "", "", "", ""
    );

    for (name, encoded) in &encoded_streams {
        let s_orac = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let dec = decode_oracle(black_box(encoded), DEFAULT_MAX_OUTPUT);
                black_box(dec.is_ok());
            }
        });
        let s_l2 = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let dec = decode_fast(black_box(encoded), DEFAULT_MAX_OUTPUT);
                black_box(dec.is_ok());
            }
        });
        let s_l3 = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let dec = run_decode_verified(black_box(encoded), DEFAULT_MAX_OUTPUT);
                black_box(dec.is_ok());
            }
        });
        let s_zc = bench_rounds(ROUNDS, codec_mib_per_round, || {
            for _ in 0..codec_iters {
                let dec = run_decode_zero_check(black_box(encoded), DEFAULT_MAX_OUTPUT);
                black_box(dec.is_ok());
            }
        });

        println!(
            "{:<28} | {:>5.0} MB/s | {:>5.0} MB/s | {:>5.0} MB/s | {:>6.0} MB/s | [{:>6.0}..{:>6.0}] MB/s | {:>7.2}x | {:>7.2}x",
            name,
            s_orac.median,
            s_l2.median,
            s_l3.median,
            s_zc.median,
            s_zc.min,
            s_zc.max,
            ratio(s_zc.median, s_l3.median),
            ratio(s_zc.median, s_orac.median),
        );
    }

    // --------------------------------------------------------------------------
    // Part B: Data-Dependent Indirect Dictionary Gather (4M lookups)
    // --------------------------------------------------------------------------
    println!(
        "\nPart B: Data-Dependent Indirect Gather (`VerifiedIndexMap`, 4,000,000 lookups × {ROUNDS} rounds)"
    );
    println!(
        "{:<30} | {:>12} | {:>12} | {:>12} | {:>19} | {:>8} | {:>8}",
        "Workload", "L0 Safe", "L3 Checked", "L3+ Guarded", "L3+ [min..max]", "L3+/L3", "L3+/L0"
    );
    println!(
        "{:-<30}-+-{:-<12}-+-{:-<12}-+-{:-<12}-+-{:-<19}-+-{:-<8}-+-{:-<8}",
        "", "", "", "", "", "", ""
    );

    let gather_n: usize = 4_000_000;
    let gather_mops = (gather_n as f64) / 1_000_000.0;
    for &(label, table_len) in &[
        ("Gather 4M -> 4K Table (L1)", 4_096usize),
        ("Gather 4M -> 64K Table (L2)", 65_536usize),
    ] {
        let mut rng = SplitMix64::new(0xB000_0001_u64.wrapping_add(table_len as u64));
        let table: Vec<u64> = (0..table_len).map(|_| rng.next_u64()).collect();
        let mask = table_len.saturating_sub(1);
        let indices: Vec<usize> = (0..gather_n)
            .map(|_| usize::try_from(rng.next_u64() & (mask as u64)).unwrap_or(0))
            .collect();
        let idx_map = VerifiedIndexMap::new(indices.clone(), table_len)
            .ok_or_else(|| String::from("Failed to construct VerifiedIndexMap"))?;

        let r_l0 = gather_sum_l0_safe(&indices, &table);
        let r_l3 = run_gather_checked(&idx_map, &table);
        let r_zc = run_gather_zero_check(&idx_map, &table);
        if r_l0 != r_l3 || r_l3 != r_zc || r_zc.is_none() {
            return Err(format!("Gather equivalence mismatch on {label}!"));
        }

        let s_l0 = bench_rounds(ROUNDS, gather_mops, || {
            black_box(gather_sum_l0_safe(black_box(&indices), black_box(&table)));
        });
        let s_l3 = bench_rounds(ROUNDS, gather_mops, || {
            black_box(run_gather_checked(black_box(&idx_map), black_box(&table)));
        });
        let s_zc = bench_rounds(ROUNDS, gather_mops, || {
            black_box(run_gather_zero_check(
                black_box(&idx_map),
                black_box(&table),
            ));
        });

        println!(
            "{:<30} | {:>6.0} M/s   | {:>6.0} M/s   | {:>6.0} M/s   | [{:>5.0}..{:>5.0}] M/s  | {:>7.2}x | {:>7.2}x",
            label,
            s_l0.median,
            s_l3.median,
            s_zc.median,
            s_zc.min,
            s_zc.max,
            ratio(s_zc.median, s_l3.median),
            ratio(s_zc.median, s_l0.median),
        );
    }

    // --------------------------------------------------------------------------
    // Part C: CSR Sparse Matrix-Vector Multiply (~1.05M nonzeros)
    // --------------------------------------------------------------------------
    println!(
        "\nPart C: CSR Sparse Matrix-Vector Multiply (`VerifiedCsrMatrix`, ~1.05M nnz × {ROUNDS} rounds)"
    );
    println!(
        "{:<30} | {:>12} | {:>12} | {:>12} | {:>19} | {:>8} | {:>8}",
        "Workload", "L0 Safe", "L3 Checked", "L3+ Guarded", "L3+ [min..max]", "L3+/L3", "L3+/L0"
    );
    println!(
        "{:-<30}-+-{:-<12}-+-{:-<12}-+-{:-<12}-+-{:-<19}-+-{:-<8}-+-{:-<8}",
        "", "", "", "", "", "", ""
    );

    for &(label, num_rows, num_cols, avg_deg) in &[
        (
            "CSR 32K×4K (~1.05M nnz, L1 x)",
            32_768usize,
            4_096usize,
            32usize,
        ),
        (
            "CSR 32K×64K (~1.05M nnz, L2 x)",
            32_768usize,
            65_536usize,
            32usize,
        ),
    ] {
        let mut rng = SplitMix64::new(0xC000_0001_u64.wrapping_add(num_cols as u64));
        let col_mask = num_cols.saturating_sub(1);
        let mut row_ptr = Vec::with_capacity(num_rows.saturating_add(1));
        let mut col_idx = Vec::with_capacity(num_rows.saturating_mul(avg_deg));
        let mut values = Vec::with_capacity(num_rows.saturating_mul(avg_deg));
        row_ptr.push(0);
        for _ in 0..num_rows {
            for _ in 0..avg_deg {
                let c = usize::try_from(rng.next_u64() & (col_mask as u64)).unwrap_or(0);
                col_idx.push(c);
                values.push(rng.next_u64());
            }
            row_ptr.push(values.len());
        }
        let nnz = values.len();
        let x: Vec<u64> = (0..num_cols).map(|_| rng.next_u64()).collect();
        let csr = VerifiedCsrMatrix::new(
            num_rows,
            num_cols,
            row_ptr.clone(),
            col_idx.clone(),
            values.clone(),
        )
        .ok_or_else(|| String::from("Failed to construct VerifiedCsrMatrix"))?;

        let y_l0 = spmv_l0_safe(num_rows, &row_ptr, &col_idx, &values, &x);
        let y_l3 = run_spmv_checked(&csr, &x);
        let y_zc = run_spmv_zero_check(&csr, &x);
        if y_l0 != y_l3 || y_l3 != y_zc || y_zc.is_none() {
            return Err(format!("CSR SpMV equivalence mismatch on {label}!"));
        }

        let spmv_iters: usize = 4;
        let nnz_mops = (nnz.saturating_mul(spmv_iters) as f64) / 1_000_000.0;

        let s_l0 = bench_rounds(ROUNDS, nnz_mops, || {
            for _ in 0..spmv_iters {
                black_box(spmv_l0_safe(
                    num_rows,
                    black_box(&row_ptr),
                    black_box(&col_idx),
                    black_box(&values),
                    black_box(&x),
                ));
            }
        });
        let s_l3 = bench_rounds(ROUNDS, nnz_mops, || {
            for _ in 0..spmv_iters {
                black_box(run_spmv_checked(black_box(&csr), black_box(&x)));
            }
        });
        let s_zc = bench_rounds(ROUNDS, nnz_mops, || {
            for _ in 0..spmv_iters {
                black_box(run_spmv_zero_check(black_box(&csr), black_box(&x)));
            }
        });

        println!(
            "{:<30} | {:>6.0} M/s   | {:>6.0} M/s   | {:>6.0} M/s   | [{:>5.0}..{:>5.0}] M/s  | {:>7.2}x | {:>7.2}x",
            label,
            s_l0.median,
            s_l3.median,
            s_zc.median,
            s_zc.min,
            s_zc.max,
            ratio(s_zc.median, s_l3.median),
            ratio(s_zc.median, s_l0.median),
        );
    }

    // --------------------------------------------------------------------------
    // Part D: Sorted Batch Binary Search (250,000 queries; isolates cmov + BCE)
    // --------------------------------------------------------------------------
    println!(
        "\nPart D: Sorted Batch Binary Search (`VerifiedSortedVec`, 250,000 queries × {ROUNDS} rounds)"
    );
    println!(
        "{:<28} | {:>10} | {:>10} | {:>11} | {:>11} | {:>17} | {:>7} | {:>7}",
        "Workload",
        "L0 Safe",
        "L3 Branch",
        "L3 cmovChk",
        "L3+ cmovOps",
        "L3+ [min..max]",
        "Ops/cChk",
        "Ops/L0"
    );
    println!(
        "{:-<28}-+-{:-<10}-+-{:-<10}-+-{:-<11}-+-{:-<11}-+-{:-<17}-+-{:-<7}-+-{:-<7}",
        "", "", "", "", "", "", "", ""
    );

    let bsearch_q: usize = 250_000;
    let bsearch_mq = (bsearch_q as f64) / 1_000_000.0;
    for &(label, arr_len) in &[
        ("BinarySearch 4K sorted (L1)", 4_096usize),
        ("BinarySearch 64K sorted (L2)", 65_536usize),
    ] {
        let mut rng = SplitMix64::new(0xD000_0001_u64.wrapping_add(arr_len as u64));
        let mut data: Vec<u64> = (0..arr_len).map(|_| rng.next_u64()).collect();
        data.sort_unstable();
        let queries: Vec<u64> = (0..bsearch_q).map(|_| rng.next_u64()).collect();
        let sorted = VerifiedSortedVec::new(data.clone())
            .ok_or_else(|| String::from("Failed to construct VerifiedSortedVec"))?;

        let r_l0 = batch_lower_bound_l0_safe(&data, &queries);
        let r_l3 = run_bsearch_checked(&sorted, &queries);
        let r_bcmov = run_bsearch_branchless_checked(&sorted, &queries);
        let r_zc = run_bsearch_zero_check(&sorted, &queries);
        if r_l0 != r_l3 || r_l3 != r_bcmov || r_bcmov != r_zc {
            return Err(format!("Binary search equivalence mismatch on {label}!"));
        }

        let s_l0 = bench_rounds(ROUNDS, bsearch_mq, || {
            black_box(batch_lower_bound_l0_safe(
                black_box(&data),
                black_box(&queries),
            ));
        });
        let s_l3 = bench_rounds(ROUNDS, bsearch_mq, || {
            black_box(run_bsearch_checked(black_box(&sorted), black_box(&queries)));
        });
        let s_bcmov = bench_rounds(ROUNDS, bsearch_mq, || {
            black_box(run_bsearch_branchless_checked(
                black_box(&sorted),
                black_box(&queries),
            ));
        });
        let s_zc = bench_rounds(ROUNDS, bsearch_mq, || {
            black_box(run_bsearch_zero_check(
                black_box(&sorted),
                black_box(&queries),
            ));
        });

        println!(
            "{:<28} | {:>5.1} Mq/s | {:>5.1} Mq/s | {:>6.1} Mq/s | {:>6.1} Mq/s | [{:>5.1}..{:>5.1}] Mq/s | {:>6.2}x | {:>6.2}x",
            label,
            s_l0.median,
            s_l3.median,
            s_bcmov.median,
            s_zc.median,
            s_zc.min,
            s_zc.max,
            ratio(s_zc.median, s_bcmov.median),
            ratio(s_zc.median, s_l0.median),
        );
    }

    // --------------------------------------------------------------------------
    // Part E: Zero-Overhead L2 Contract Macro Proof
    // --------------------------------------------------------------------------
    println!(
        "\nPart E: Zero-Overhead L2 Contract Macro Proof (`#[reins::requires]` + `invariant!` + `#[reins::ensures]`)"
    );
    let buf = make_high_entropy(4 * 1024 * 1024);
    let contract_iters: usize = 16; // 64 MiB per round × 11 rounds
    let contract_mib = (buf.len().saturating_mul(contract_iters) as f64) / (1024.0 * 1024.0);

    let r1 = sum_with_contracts(black_box(&buf));
    let r2 = sum_raw_no_contracts(black_box(&buf));
    if r1 != r2 {
        return Err(String::from("Contract vs raw checksum mismatch!"));
    }

    let s_raw = bench_rounds(ROUNDS, contract_mib, || {
        let mut raw_acc: u64 = 0;
        for _ in 0..contract_iters {
            raw_acc ^= sum_raw_no_contracts(black_box(&buf));
        }
        black_box(raw_acc);
    });
    let s_con = bench_rounds(ROUNDS, contract_mib, || {
        let mut con_acc: u64 = 0;
        for _ in 0..contract_iters {
            con_acc ^= sum_with_contracts(black_box(&buf));
        }
        black_box(con_acc);
    });
    let delta_pct = if s_raw.median > 0.0 {
        ((s_con.median - s_raw.median) / s_raw.median) * 100.0
    } else {
        0.0
    };

    println!(
        "  Raw loop (no contracts):           {:>8.1} MB/s (median of {ROUNDS} rounds)",
        s_raw.median
    );
    println!(
        "  With requires/invariant/ensures:   {:>8.1} MB/s ({delta_pct:+.2}% noise delta)",
        s_con.median
    );
    println!("  Bit-exact result agreement:        PASS (0x{r1:016X} == 0x{r2:016X})");
    println!(
        "============================================================================================================\n"
    );

    Ok(())
}

fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("[throughput_bench FAILED]\n{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
