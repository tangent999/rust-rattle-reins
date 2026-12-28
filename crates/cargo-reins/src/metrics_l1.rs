//! Phase 2 (Assurance Level L1) coverage (`cargo-llvm-cov`) and mutation testing
//! (`cargo-mutants`) verification gates.
//!
//! - **Coverage (`cargo-llvm-cov`)**: measures line and region coverage for
//!   `L1+` crates' `src/` files, explicitly exposing unreachable/untested silent
//!   fallback branches (Section 1.3 of the roadmap).
//! - **Mutation Testing (`cargo-mutants`)**: automates Rattle `large.md` Step 12
//!   ("Finish by planting bugs"), enforcing a minimum mutation kill score on
//!   `L1+` implementations.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as JsonValue;

use crate::config::{
    AssuranceLevel, MemberInfo, ReinsConfig, WorkspaceInfo, cargo_command, normalize_slashes,
};

#[derive(Debug, Clone)]
struct FileCovSummary {
    filename: String,
    lines_covered: u64,
    lines_count: u64,
    regions_covered: u64,
    regions_count: u64,
}

impl FileCovSummary {
    fn line_pct(&self) -> f64 {
        pct_u64(self.lines_covered, self.lines_count)
    }

    fn region_pct(&self) -> f64 {
        pct_u64(self.regions_covered, self.regions_count)
    }
}

#[derive(Debug, Clone)]
struct CrateCovSummary {
    files: Vec<FileCovSummary>,
    lines_covered: u64,
    lines_count: u64,
    regions_covered: u64,
    regions_count: u64,
}

impl CrateCovSummary {
    fn line_pct(&self) -> f64 {
        pct_u64(self.lines_covered, self.lines_count)
    }

    fn region_pct(&self) -> f64 {
        pct_u64(self.regions_covered, self.regions_count)
    }
}

#[derive(Debug, Clone)]
struct MissedMutant {
    file: String,
    line: u64,
    function: String,
    replacement: String,
}

#[derive(Debug, Clone)]
struct MutantsSummary {
    caught: usize,
    allocation_failures: usize,
    missed: usize,
    timeout: usize,
    unviable: usize,
    missed_details: Vec<MissedMutant>,
}

impl MutantsSummary {
    fn score_pct(&self) -> f64 {
        // Infinite loops killed by test timeouts count as detected mutants.
        let detected = self.caught.saturating_add(self.timeout);
        let tested = detected
            .saturating_add(self.missed)
            .saturating_add(self.allocation_failures);
        pct_usize(detected, tested)
    }
}

fn pct_u64(covered: u64, total: u64) -> f64 {
    if total == 0 {
        return 100.0;
    }
    let cov = u32::try_from(covered).unwrap_or(u32::MAX);
    let tot = u32::try_from(total).unwrap_or(u32::MAX);
    (f64::from(cov) / f64::from(tot)) * 100.0
}

fn pct_usize(covered: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let cov = u32::try_from(covered).unwrap_or(u32::MAX);
    let tot = u32::try_from(total).unwrap_or(u32::MAX);
    (f64::from(cov) / f64::from(tot)) * 100.0
}

fn parse_llvm_cov_summary(
    json_bytes: &[u8],
    src_prefix_norm: &str,
) -> Result<CrateCovSummary, String> {
    let root: JsonValue = serde_json::from_slice(json_bytes)
        .map_err(|err| format!("Failed to parse `cargo llvm-cov --json` output: {err}"))?;

    let data_arr = root
        .get("data")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("`cargo llvm-cov --json` missing `data` array"))?;
    let first = data_arr
        .first()
        .ok_or_else(|| String::from("`cargo llvm-cov --json` `data` array is empty"))?;
    let files_arr = first
        .get("files")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("`cargo llvm-cov --json` missing `files` array"))?;

    let mut files = Vec::new();
    let mut lines_covered: u64 = 0;
    let mut lines_count: u64 = 0;
    let mut regions_covered: u64 = 0;
    let mut regions_count: u64 = 0;

    let norm_needle = if src_prefix_norm.is_empty() {
        String::from("/src/")
    } else {
        format!("/{}/src/", src_prefix_norm.trim_matches('/'))
    };
    let rel_needle = if src_prefix_norm.is_empty() {
        String::from("src/")
    } else {
        format!("{}/src/", src_prefix_norm.trim_matches('/'))
    };

    for entry in files_arr {
        let Some(filename_raw) = entry.get("filename").and_then(JsonValue::as_str) else {
            continue;
        };
        let filename_norm = normalize_slashes(filename_raw);
        if !filename_norm.contains(&norm_needle) && !filename_norm.starts_with(&rel_needle) {
            continue;
        }

        let Some(summary) = entry.get("summary") else {
            continue;
        };
        let l_cov = summary
            .get("lines")
            .and_then(|v| v.get("covered"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let l_cnt = summary
            .get("lines")
            .and_then(|v| v.get("count"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let r_cov = summary
            .get("regions")
            .and_then(|v| v.get("covered"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let r_cnt = summary
            .get("regions")
            .and_then(|v| v.get("count"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);

        lines_covered = lines_covered.saturating_add(l_cov);
        lines_count = lines_count.saturating_add(l_cnt);
        regions_covered = regions_covered.saturating_add(r_cov);
        regions_count = regions_count.saturating_add(r_cnt);

        let short_name = filename_norm
            .find(&rel_needle)
            .and_then(|pos| filename_norm.get(pos..))
            .map_or(filename_norm.clone(), String::from);

        files.push(FileCovSummary {
            filename: short_name,
            lines_covered: l_cov,
            lines_count: l_cnt,
            regions_covered: r_cov,
            regions_count: r_cnt,
        });
    }

    if files.is_empty() {
        return Err(format!(
            "No source files matching `{rel_needle}` were found in `cargo llvm-cov` report"
        ));
    }

    files.sort_by(|a, b| a.filename.cmp(&b.filename));

    Ok(CrateCovSummary {
        files,
        lines_covered,
        lines_count,
        regions_covered,
        regions_count,
    })
}

fn parse_mutants_outcomes(
    json_bytes: &[u8],
    logs: Option<&Path>,
) -> Result<MutantsSummary, String> {
    let root: JsonValue = serde_json::from_slice(json_bytes)
        .map_err(|err| format!("Failed to parse `outcomes.json`: {err}"))?;

    let outcomes = root
        .get("outcomes")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("`outcomes.json` missing `outcomes` array"))?;

    let mut caught: usize = 0;
    let mut allocation_failures: usize = 0;
    let mut missed: usize = 0;
    let mut timeout: usize = 0;
    let mut unviable: usize = 0;
    let mut missed_details = Vec::new();
    let mut baseline = false;

    for item in outcomes {
        let summary = item
            .get("summary")
            .and_then(JsonValue::as_str)
            .ok_or("Missing mutation outcome")?;
        // Skip the baseline unmutated test run entry (`scenario == "Baseline"`).
        if item
            .get("scenario")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s == "Baseline")
        {
            if summary != "Success" {
                return Err("Unmutated baseline did not pass".into());
            }
            baseline = true;
            continue;
        }

        match summary {
            "CaughtMutant" => {
                if let Some(dir) = logs
                    && crate::mutation::allocation_failed(
                        dir,
                        item.get("log_path")
                            .and_then(JsonValue::as_str)
                            .ok_or("Missing test log path")?,
                    )?
                {
                    allocation_failures = allocation_failures.saturating_add(1);
                    println!(
                        "  Allocation failure (no detection credit): {}",
                        item.get("log_path").unwrap_or(&JsonValue::Null)
                    );
                } else {
                    caught = caught.saturating_add(1);
                }
            }
            "MissedMutant" => {
                missed = missed.saturating_add(1);
                if let Some(mutant) = item.get("scenario").and_then(|s| s.get("Mutant")) {
                    let file = mutant
                        .get("file")
                        .and_then(JsonValue::as_str)
                        .map_or_else(|| String::from("<unknown>"), normalize_slashes);
                    let line = mutant
                        .get("span")
                        .and_then(|sp| sp.get("start"))
                        .and_then(|st| st.get("line"))
                        .and_then(JsonValue::as_u64)
                        .unwrap_or(0);
                    let function = mutant
                        .get("function")
                        .and_then(|f| f.get("function_name"))
                        .and_then(JsonValue::as_str)
                        .map_or_else(|| String::from("<unknown>"), String::from);
                    let replacement = mutant
                        .get("replacement")
                        .and_then(JsonValue::as_str)
                        .map_or_else(|| String::from("<unknown>"), String::from);
                    missed_details.push(MissedMutant {
                        file,
                        line,
                        function,
                        replacement,
                    });
                }
            }
            "Timeout" => timeout = timeout.saturating_add(1),
            "Unviable" => unviable = unviable.saturating_add(1),
            _ => return Err(format!("Unexpected mutation outcome: {summary}")),
        }
    }
    if !baseline {
        return Err("Missing unmutated baseline".into());
    }
    Ok(MutantsSummary {
        caught,
        allocation_failures,
        missed,
        timeout,
        unviable,
        missed_details,
    })
}

fn select_l1_targets<'a>(ws: &'a WorkspaceInfo, cfg: &ReinsConfig) -> Vec<&'a MemberInfo> {
    let explicit = cfg.crates_at_least(ws, AssuranceLevel::L1);
    if !explicit.is_empty() {
        return explicit;
    }
    if let Some(demo) = ws.members.iter().find(|m| m.name == "reins-demo") {
        return vec![demo];
    }
    ws.members.iter().collect()
}

/// Runs `cargo-llvm-cov` across all `L1+` crates and enforces `.reins.toml` `[l1]`
/// line & region coverage thresholds.
pub(crate) fn run_coverage_gate(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    println!("[reins L1] Running source coverage gate (`cargo llvm-cov`)...");

    let check = cargo_command(&ws.root)
        .args(["llvm-cov", "--version"])
        .output();
    match check {
        Ok(out) if out.status.success() => {}
        _ => {
            return Err(String::from(
                "Coverage gate requested, but `cargo-llvm-cov` is not installed.\n\
                 Install with: rustup component add llvm-tools-preview && cargo install --locked cargo-llvm-cov",
            ));
        }
    }

    let targets = select_l1_targets(ws, cfg);
    let mut failures = Vec::new();

    for member in targets {
        println!(
            "  Measuring line & region coverage for `{}` [{}]...",
            member.name,
            cfg.level_for(&member.name)
        );
        let output = cargo_command(&ws.root)
            .args([
                "llvm-cov",
                "--no-cfg-coverage",
                "--package",
                &member.name,
                "--lib",
                "--tests",
                "--summary-only",
                "--json",
                "--",
                "--include-ignored",
            ])
            .output()
            .map_err(|err| {
                format!(
                    "Failed to invoke `cargo llvm-cov` for `{}`: {err}",
                    member.name
                )
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let extra_hint = if stderr.contains("profiler_builtins") {
                "\nHint: The `windows-gnu` toolchain does not ship LLVM's `profiler_builtins` runtime.\n\
                 Run coverage with `windows-msvc` (`rustup default stable-x86_64-pc-windows-msvc` + `rustup component add llvm-tools-preview`), WSL2, Linux, or macOS."
            } else {
                ""
            };
            return Err(format!(
                "`cargo llvm-cov` failed for `{}`:\n{}{extra_hint}",
                member.name,
                stderr.trim()
            ));
        }

        let summary = parse_llvm_cov_summary(&output.stdout, &member.member_rel_dir)?;
        for file in &summary.files {
            println!(
                "    {:<48} lines {:>5.1}% ({}/{})  regions {:>5.1}% ({}/{})",
                file.filename,
                file.line_pct(),
                file.lines_covered,
                file.lines_count,
                file.region_pct(),
                file.regions_covered,
                file.regions_count,
            );
        }

        let line_pct = summary.line_pct();
        let region_pct = summary.region_pct();

        if line_pct < cfg.l1.min_line_coverage || region_pct < cfg.l1.min_region_coverage {
            failures.push(format!(
                "  - `{}`: lines {:.1}% (min {:.1}%), regions {:.1}% (min {:.1}%) — inspect uncovered fallback branches!",
                member.name,
                line_pct,
                cfg.l1.min_line_coverage,
                region_pct,
                cfg.l1.min_region_coverage,
            ));
        } else {
            println!(
                "  OK (`{}`: lines {:.1}% >= {:.1}%, regions {:.1}% >= {:.1}%)",
                member.name,
                line_pct,
                cfg.l1.min_line_coverage,
                region_pct,
                cfg.l1.min_region_coverage,
            );
        }
    }

    if !failures.is_empty() {
        return Err(format!("L1 coverage gate FAILED:\n{}", failures.join("\n")));
    }

    Ok(())
}

/// Runs `cargo-mutants` across all `L1+` crates and enforces `.reins.toml` `[l1]`
/// minimum mutation score (automating Rattle `large.md` Step 12: planting bugs).
pub(crate) fn run_mutants_gate(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
    in_diff: Option<&Path>,
) -> Result<(), String> {
    println!("[reins L1] Running mutation testing gate (`cargo mutants`)...");

    let check = cargo_command(&ws.root)
        .args(["mutants", "--version"])
        .output();
    match check {
        Ok(out) if out.status.success() => {}
        _ => {
            return Err(String::from(
                "Mutation testing gate requested, but `cargo-mutants` is not installed.\n\
                 Install with: cargo install --locked cargo-mutants",
            ));
        }
    }

    let targets = select_l1_targets(ws, cfg);
    let mut failures = Vec::new();
    let mut inconclusive = Vec::new();
    let out_base: PathBuf = ws.root.join("target").join("reins-mutants");
    fs::create_dir_all(&out_base)
        .map_err(|err| format!("Failed to create `{}`: {err}", out_base.display()))?;

    for member in targets {
        if cfg.level_for(&member.name) == AssuranceLevel::L3 {
            println!(
                "  SKIP (`{}` [L3]: `cargo-mutants` does not mutate inside `verus! {{ ... }}` macro blocks; \
                 functional correctness is deductively proved by `cargo reins verus`)",
                member.name
            );
            continue;
        }
        let pkg_out = out_base.join(&member.name);
        if pkg_out.exists() {
            fs::remove_dir_all(&pkg_out)
                .map_err(|err| format!("Failed to clean `{}`: {err}", pkg_out.display()))?;
        }
        fs::create_dir_all(&pkg_out)
            .map_err(|err| format!("Failed to create `{}`: {err}", pkg_out.display()))?;

        println!(
            "  Planting mutants in `{}` [{}] (min score >= {:.1}%)...",
            member.name,
            cfg.level_for(&member.name),
            cfg.l1.min_mutation_score
        );

        let mut cmd = cargo_command(&ws.root);
        cmd.arg("mutants");
        crate::mutation::configure(&mut cmd)?;
        cmd.args([
            "--package",
            &member.name,
            "--output",
            &pkg_out.display().to_string(),
            // Never waste time mutating `#[cfg(kani)] mod kani_proofs` harnesses
            // that are compiled out during `cargo test`.
            "--exclude-re",
            "kani_proofs::",
        ]);

        if cfg.l1.mutants_exclude_spec && !cfg.protected_file_prefix.is_empty() {
            let pattern = format!("**/{}*.rs", cfg.protected_file_prefix);
            cmd.args(["--exclude", &pattern]);
        }

        if let Some(diff_path) = in_diff {
            cmd.args(["--in-diff", &diff_path.display().to_string()]);
        }

        let status = cmd.status().map_err(|err| {
            format!(
                "incomplete Failed to invoke `cargo mutants` for `{}`: {err}",
                member.name
            )
        })?;

        // Exit code 0 = all caught; 2 = some missed; 3 = some timed out.
        // Any other code indicates baseline build/test failure.
        let code = status.code().unwrap_or(1);
        if code != 0 && code != 2 && code != 3 {
            return Err(format!(
                "incomplete Mutation run aborted for {} ({status}). Check the baseline and tool log.",
                member.name
            ));
        }

        let outcomes_path = pkg_out.join("mutants.out").join("outcomes.json");
        let raw = fs::read(&outcomes_path).map_err(|err| {
            format!(
                "incomplete Failed to read `{}` after `cargo mutants`: {err}",
                outcomes_path.display()
            )
        })?;
        let summary = parse_mutants_outcomes(&raw, outcomes_path.parent())
            .map_err(|e| format!("incomplete {e}"))?;
        let detected = summary.caught.saturating_add(summary.timeout);
        let tested = detected
            .saturating_add(summary.missed)
            .saturating_add(summary.allocation_failures);

        if tested == 0 {
            if in_diff.is_some() {
                println!(
                    "  OK (`{}`: 0 viable mutants in diff; {} unviable skipped)",
                    member.name, summary.unviable
                );
                continue;
            }
            failures.push(format!(
                "  - `{}`: 0 testable mutants generated ({} unviable, {} timeout)",
                member.name, summary.unviable, summary.timeout
            ));
            continue;
        }

        let score = summary.score_pct();
        println!(
            "  Summary (`{}`): caught={}, missed={}, timeout={}, allocation_failures={}, unviable={} -> score {:.1}% (min {:.1}%)",
            member.name,
            summary.caught,
            summary.missed,
            summary.timeout,
            summary.allocation_failures,
            summary.unviable,
            score,
            cfg.l1.min_mutation_score
        );

        if !summary.missed_details.is_empty() {
            println!("  Missed mutants in `{}`:", member.name);
            for m in &summary.missed_details {
                println!(
                    "    - {}:{} in `{}` -> replace with `{}`",
                    m.file, m.line, m.function, m.replacement
                );
            }
        }

        if score < cfg.l1.min_mutation_score
            && summary.allocation_failures > 0
            && pct_usize(detected.saturating_add(summary.allocation_failures), tested)
                >= cfg.l1.min_mutation_score
        {
            inconclusive.push(member.name.as_str());
        } else if score < cfg.l1.min_mutation_score {
            failures.push(format!(
                "  - `{}`: mutation score {:.1}% ({}/{}) < required {:.1}%",
                member.name, score, detected, tested, cfg.l1.min_mutation_score
            ));
        } else {
            println!(
                "  OK (`{}` mutation score {:.1}% >= {:.1}%)",
                member.name, score, cfg.l1.min_mutation_score
            );
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "L1 mutation testing gate FAILED:\n{}",
            failures.join("\n")
        ));
    }

    if !inconclusive.is_empty() {
        return Err(format!(
            "incomplete Mutation score inconclusive for {} due to allocation failures",
            inconclusive.join(", ")
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_llvm_cov_json_and_filters_to_member_src() {
        let sample = br#"{
            "data": [{
                "files": [
                    {
                        "filename": "/repo/crates/reins-demo/src/fast_codec.rs",
                        "summary": {
                            "lines": {"count": 100, "covered": 92},
                            "regions": {"count": 50, "covered": 45}
                        }
                    },
                    {
                        "filename": "/repo/crates/reins-demo/tests/spec_equivalence.rs",
                        "summary": {
                            "lines": {"count": 200, "covered": 10},
                            "regions": {"count": 100, "covered": 5}
                        }
                    }
                ]
            }]
        }"#;

        let summary = parse_llvm_cov_summary(sample, "crates/reins-demo").expect("parse cov");
        assert_eq!(summary.files.len(), 1);
        assert_eq!(summary.lines_covered, 92);
        assert_eq!(summary.lines_count, 100);
        assert_eq!(summary.regions_covered, 45);
        assert_eq!(summary.regions_count, 50);
        assert!(summary.line_pct() > 91.9 && summary.line_pct() < 92.1);
        assert!(summary.region_pct() > 89.9 && summary.region_pct() < 90.1);
    }

    #[test]
    fn parses_cargo_mutants_outcomes_json() {
        let sample = br#"{
            "outcomes": [
                {"scenario": "Baseline", "summary": "Success"},
                {"scenario": {"Mutant": {"file": "crates/reins-demo/src/fast_codec.rs", "span": {"start": {"line": 42}}, "function": {"function_name": "encode_fast"}, "replacement": "vec![]"}}, "summary": "CaughtMutant"},
                {"scenario": {"Mutant": {"file": "crates/reins-demo/src/fast_codec.rs", "span": {"start": {"line": 77}}, "function": {"function_name": "hash3"}, "replacement": "0"}}, "summary": "MissedMutant"},
                {"scenario": {"Mutant": {"file": "crates/reins-demo/src/fast_codec.rs", "span": {"start": {"line": 88}}, "function": {"function_name": "decode_fast"}, "replacement": "Ok(vec![])"}}, "summary": "CaughtMutant"},
                {"scenario": {"Mutant": {"file": "crates/reins-demo/src/fast_codec.rs", "span": {"start": {"line": 99}}, "function": {"function_name": "helper"}, "replacement": "()"}}, "summary": "Unviable"}
            ]
        }"#;

        let summary = parse_mutants_outcomes(sample, None).expect("parse outcomes");
        assert_eq!(summary.caught, 2);
        assert_eq!(summary.missed, 1);
        assert_eq!(summary.unviable, 1);
        assert_eq!(summary.missed_details.len(), 1);
        assert_eq!(summary.missed_details[0].line, 77);
        assert!(summary.score_pct() > 66.0 && summary.score_pct() < 67.0);
    }
}
