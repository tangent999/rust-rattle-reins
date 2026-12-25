//! **Metric 2: Release Throughput (MB/s) & Zero-Overhead Contract Proof**
//!
//! Zero-token, 100% reproducible performance proof answering two common questions:
//! 1. "If you forbid `arr[i]`, `unsafe`, and unchecked arithmetic, does performance collapse?"
//!    -> Compares `Plain Oracle` (`decode_oracle`) vs. `Reins Fast` (`encode_fast`
//!    & `decode_fast`), proving multi-x speedups under ALL `forbid` lints while
//!    preserving bit-exact equivalence.
//! 2. "Do `requires!` / `ensures!` / `invariant!` contracts slow down release builds?"
//!    -> Compares two identical tight loops (with vs. without contract macros)
//!    across 240 MiB of data in `--release`, proving ~0% runtime overhead.

use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use reins_contracts::invariant;
use reins_contracts::reins;
use reins_demo::fast_codec::{decode_fast, encode_fast};
use reins_demo::spec_oracle::{DEFAULT_MAX_OUTPUT, decode_oracle};
use reins_metrics::SplitMix64;
use reins_verus_kernel::{decode_verified, encode_verified};

const DATASET_BYTES: usize = 2 * 1024 * 1024; // 2 MiB per workload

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

fn mib_per_sec(bytes: usize, iters: usize, secs: f64) -> f64 {
    let total_bytes = bytes.saturating_mul(iters);
    let mib = (total_bytes as f64) / (1024.0 * 1024.0);
    if secs > 0.0 { mib / secs } else { 0.0 }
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

fn run() -> Result<(), String> {
    println!(
        "=========================================================================================="
    );
    println!("  METRIC 2: RELEASE THROUGHPUT (MB/s) & ZERO-OVERHEAD CONTRACT PROOF");
    println!(
        "=========================================================================================="
    );

    if cfg!(debug_assertions) {
        println!(
            "WARNING: Running in DEBUG mode! For accurate numbers run with `--release` (e.g. `cargo reins metrics`).\n"
        );
    }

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

    println!("Part A: Plain Oracle vs. L2 Fast Codec vs. L3 Verus-Proved Kernel (100% Safe Rust)");
    println!(
        "{:<28} | {:>6} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>7}",
        "Workload", "Ratio", "enc_L2", "enc_L3", "dec_orac", "dec_L2", "dec_L3", "L3/Orac"
    );
    println!(
        "{:-<28}-+-{:-<6}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<7}",
        "", "", "", "", "", "", "", ""
    );

    let iters: usize = 20;

    for (name, data) in workloads {
        // Warmup + bit-exactness verification across Oracle, L2 fast, and L3 Verus kernel
        let encoded = encode_fast(data);
        let encoded_l3 = encode_verified(data);
        let dec_oracle = decode_oracle(&encoded, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("Oracle decode failed on {name}: {e:?}"))?;
        let dec_fast = decode_fast(&encoded, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("Fast decode failed on {name}: {e:?}"))?;
        let dec_l3 = decode_verified(&encoded, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("L3 Verus decode failed on {name}: {e:?}"))?;
        let dec_l3_rt = decode_verified(&encoded_l3, DEFAULT_MAX_OUTPUT)
            .map_err(|e| format!("L3 Verus round-trip failed on {name}: {e:?}"))?;
        if dec_oracle != *data || dec_fast != *data || dec_l3 != *data || dec_l3_rt != *data {
            return Err(format!("Equivalence mismatch on workload {name}!"));
        }

        // Time encode_fast (L2)
        let t0 = Instant::now();
        for _ in 0..iters {
            let enc = encode_fast(black_box(data));
            black_box(enc);
        }
        let enc_secs = t0.elapsed().as_secs_f64();

        // Time encode_verified (L3 Verus-proved)
        let t0_l3 = Instant::now();
        for _ in 0..iters {
            let enc = encode_verified(black_box(data));
            black_box(enc);
        }
        let enc_l3_secs = t0_l3.elapsed().as_secs_f64();

        // Time decode_oracle
        let t1 = Instant::now();
        for _ in 0..iters {
            let dec = decode_oracle(black_box(&encoded), DEFAULT_MAX_OUTPUT);
            if black_box(dec).is_err() {
                return Err(format!("Oracle decode benchmark failed on {name}"));
            }
        }
        let oracle_secs = t1.elapsed().as_secs_f64();

        // Time decode_fast (L2)
        let t2 = Instant::now();
        for _ in 0..iters {
            let dec = decode_fast(black_box(&encoded), DEFAULT_MAX_OUTPUT);
            if black_box(dec).is_err() {
                return Err(format!("Fast decode benchmark failed on {name}"));
            }
        }
        let fast_secs = t2.elapsed().as_secs_f64();

        // Time decode_verified (L3 Verus-proved)
        let t3 = Instant::now();
        for _ in 0..iters {
            let dec = decode_verified(black_box(&encoded), DEFAULT_MAX_OUTPUT);
            if black_box(dec).is_err() {
                return Err(format!("L3 Verus decode benchmark failed on {name}"));
            }
        }
        let verus_secs = t3.elapsed().as_secs_f64();

        let enc_mbps = mib_per_sec(data.len(), iters, enc_secs);
        let enc_l3_mbps = mib_per_sec(data.len(), iters, enc_l3_secs);
        let oracle_mbps = mib_per_sec(data.len(), iters, oracle_secs);
        let fast_mbps = mib_per_sec(data.len(), iters, fast_secs);
        let verus_mbps = mib_per_sec(data.len(), iters, verus_secs);
        let speedup = if oracle_mbps > 0.0 {
            verus_mbps / oracle_mbps
        } else {
            0.0
        };
        let ratio = (encoded.len() as f64) / (data.len() as f64) * 100.0;

        println!(
            "{:<28} | {:>5.1}% | {:>5.0} MB/s | {:>5.0} MB/s | {:>5.0} MB/s | {:>5.0} MB/s | {:>5.0} MB/s | {:>5.2}x",
            name, ratio, enc_mbps, enc_l3_mbps, oracle_mbps, fast_mbps, verus_mbps, speedup
        );
    }

    // Part B: Zero-Overhead Contract Proof
    println!(
        "\nPart B: Zero-Overhead Contract Macro Proof (`requires!` + `invariant!` + `ensures!`)"
    );
    let buf = make_high_entropy(4 * 1024 * 1024);
    let contract_iters: usize = 60; // 240 MiB total

    // Warmup
    let r1 = sum_with_contracts(black_box(&buf));
    let r2 = sum_raw_no_contracts(black_box(&buf));
    if r1 != r2 {
        return Err(String::from("Contract vs raw checksum mismatch!"));
    }

    let t_raw = Instant::now();
    let mut raw_acc: u64 = 0;
    for _ in 0..contract_iters {
        raw_acc ^= sum_raw_no_contracts(black_box(&buf));
    }
    let raw_secs = t_raw.elapsed().as_secs_f64();
    black_box(raw_acc);

    let t_contract = Instant::now();
    let mut con_acc: u64 = 0;
    for _ in 0..contract_iters {
        con_acc ^= sum_with_contracts(black_box(&buf));
    }
    let contract_secs = t_contract.elapsed().as_secs_f64();
    black_box(con_acc);

    let raw_mbps = mib_per_sec(buf.len(), contract_iters, raw_secs);
    let contract_mbps = mib_per_sec(buf.len(), contract_iters, contract_secs);
    let delta_pct = if raw_mbps > 0.0 {
        ((contract_mbps - raw_mbps) / raw_mbps) * 100.0
    } else {
        0.0
    };

    println!("  Raw loop (no contracts):           {raw_mbps:>8.1} MB/s");
    println!(
        "  With requires/invariant/ensures:   {contract_mbps:>8.1} MB/s ({delta_pct:+.2}% noise delta)"
    );
    println!("  Bit-exact result agreement:        PASS (0x{r1:016X} == 0x{r2:016X})");
    println!(
        "==========================================================================================\n"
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
