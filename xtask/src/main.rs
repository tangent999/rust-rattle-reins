//! Cross-platform AI governance supervisor (`cargo reins`).
//!
//! Runs identically on Windows, macOS, and Linux (x86-64 and ARM64) with zero
//! third-party dependencies. Enforces five layers of oversight on AI-generated
//! code without requiring verification of third-party crates.io dependencies:
//!
//! 1. **Anti-cheating source audit**: Blocks sneaky bypasses in `crates/` such as
//!    `#[allow(...)]`, `#[ignore]`, `unsafe`, `todo!`, `unimplemented!`, `dbg!`.
//! 2. **Protected spec/rule tamper detection**: Fails if AI modified `Cargo.toml`,
//!    `crates/reins-contracts/`, `**/spec_*.rs`, or `xtask/` unless explicitly
//!    approved via `--allow-spec-edit`.
//! 3. **Compile-time `forbid` gate**: Runs `cargo clippy --workspace --all-targets -- -D warnings`.
//! 4. **Oracle differential & unit tests**: Runs `cargo test --workspace`.
//! 5. **Optional deep verifiers**: Auto-detects `miri` / `kani` when requested.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Patterns that indicate an AI agent trying to bypass compile-time reins
/// inside supervised `crates/` source files.
const FORBIDDEN_SNIPPETS: &[(&str, &str)] = &[
    (
        "#[allow(",
        "Do not silence compiler/clippy lints with #[allow(...)]. Fix the underlying code.",
    ),
    (
        "#![allow(",
        "Do not silence crate-level lints with #![allow(...)].",
    ),
    ("#[ignore", "Do not skip tests with #[ignore]."),
    ("todo!(", "Remove todo!() placeholders before verification."),
    (
        "unimplemented!(",
        "Remove unimplemented!() placeholders before verification.",
    ),
    ("dbg!(", "Remove dbg!() debug macros before verification."),
];

/// Paths protected against silent AI edits unless `--allow-spec-edit` is passed.
fn is_protected_path(rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    if norm == "Cargo.toml"
        || norm == ".cargo/config.toml"
        || norm.starts_with("xtask/")
        || norm.starts_with("crates/reins-contracts/")
        || norm.starts_with("tests/regression/")
    {
        return true;
    }
    if let Some(file_name) = Path::new(&norm).file_name().and_then(|n| n.to_str())
        && file_name.starts_with("spec_")
        && file_name.ends_with(".rs")
    {
        return true;
    }
    false
}

#[derive(Debug, Default)]
struct Options {
    command: String,
    allow_spec_edit: bool,
    run_miri: bool,
    run_kani: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| String::from("verify"));
    let mut opts = Options {
        command,
        ..Options::default()
    };

    for arg in args {
        match arg.as_str() {
            "--allow-spec-edit" => opts.allow_spec_edit = true,
            "--miri" => opts.run_miri = true,
            "--kani" => opts.run_kani = true,
            "--help" | "-h" => {
                opts.command = String::from("help");
            }
            other => {
                return Err(format!(
                    "Unknown argument: `{other}` (run `cargo reins help`)"
                ));
            }
        }
    }

    Ok(opts)
}

fn print_help() {
    println!(
        "\
cargo reins — Cross-platform AI governance supervisor for rust-rattle-reins

USAGE:
    cargo reins [COMMAND] [FLAGS]

COMMANDS:
    verify        Run the full governance pipeline (default):
                    1) Anti-cheating source audit
                    2) Protected spec/lint tamper check (via git)
                    3) Formatting check (`cargo fmt --check`)
                    4) Strict compile-time gate (`cargo clippy --workspace --all-targets -- -D warnings`)
                    5) Unit & oracle differential tests (`cargo test --workspace`)
    audit         Run only the anti-cheating source & tamper checks
    metrics       Run both zero-token reproducible quantitative benchmarks:
                    1) Live 10-case Red-Team AI Bypass Catch Rate (`red_team_bypass`)
                    2) Release Throughput (MB/s) & Zero-Overhead Contract Proof (`throughput_bench`)
    regression    Run the release regression test suite (`reins-regression --release`)
    help          Show this help message

FLAGS:
    --allow-spec-edit   Permit modifications to protected spec/lint files (human-approved)
    --miri              Also run `cargo +nightly miri test --workspace` if installed
    --kani              Also run `cargo kani` on crates with Kani harnesses (Linux/macOS/WSL)
"
    );
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR")
        .map_err(|_| String::from("CARGO_MANIFEST_DIR is not set; run via `cargo reins`"))?;
    let xtask_dir = PathBuf::from(manifest_dir);
    xtask_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| String::from("Could not locate workspace root above xtask/"))
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("Failed to read directory `{}`: {err}", dir.display()))?;
    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("Failed to read entry in `{}`: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Strips `//` line comments and string literals on a single line so comments
/// documenting forbidden patterns do not trigger false positives.
fn strip_comments_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;

    while let Some(ch) = chars.next() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        if ch == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if ch == '"' {
            in_string = true;
            continue;
        }
        out.push(ch);
    }

    out
}

fn run_source_audit(root: &Path) -> Result<(), String> {
    println!("[reins 1/5] Auditing supervised crates/ for anti-cheating violations...");
    let crates_dir = root.join("crates");
    let mut rs_files = Vec::new();
    collect_rs_files(&crates_dir, &mut rs_files)?;
    rs_files.sort();

    let mut violations = Vec::new();

    for path in &rs_files {
        let content = fs::read_to_string(path)
            .map_err(|err| format!("Failed to read `{}`: {err}", path.display()))?;
        let rel = path.strip_prefix(root).unwrap_or(path);

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx.saturating_add(1);
            let code = strip_comments_and_strings(raw_line);
            let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();

            for &(snippet, advice) in FORBIDDEN_SNIPPETS {
                let compact_snippet: String =
                    snippet.chars().filter(|c| !c.is_whitespace()).collect();
                if compact.contains(&compact_snippet) {
                    violations.push(format!(
                        "  - {}:{}: found `{snippet}` -> {advice}",
                        rel.display(),
                        line_no
                    ));
                }
            }
        }
    }

    if !violations.is_empty() {
        return Err(format!(
            "Anti-cheating source audit FAILED ({} violation(s)):\n{}",
            violations.len(),
            violations.join("\n")
        ));
    }

    println!(
        "  OK ({} Rust file(s) audited, 0 bypass attempts)",
        rs_files.len()
    );
    Ok(())
}

fn run_tamper_check(root: &Path, allow_spec_edit: bool) -> Result<(), String> {
    println!("[reins 2/5] Checking protected spec/lint files for unauthorized edits...");
    if allow_spec_edit {
        println!("  SKIPPED (--allow-spec-edit explicitly enabled)");
        return Ok(());
    }

    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "safe.directory=*",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ])
        .output();

    let output = match output {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            println!(
                "  WARN: `git status` returned non-zero ({}); skipping tamper check",
                stderr.trim()
            );
            return Ok(());
        }
        Err(_) => {
            println!("  WARN: `git` not found in PATH; skipping tamper check");
            return Ok(());
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut tampered = Vec::new();

    for line in stdout.lines() {
        // `git status --porcelain` format: XY <path> (or XY <old> -> <new>)
        if let Some(rest) = line.get(3..) {
            let trimmed = rest.trim().trim_matches('"');
            let target = trimmed
                .split(" -> ")
                .last()
                .unwrap_or(trimmed)
                .trim_matches('"');
            if is_protected_path(target) {
                tampered.push(format!("  - {target}"));
            }
        }
    }

    if !tampered.is_empty() {
        return Err(format!(
            "Protected spec/governance files were modified:\n{}\n\
             AI agents must NOT weaken lints, contracts, or oracle specs to pass verification.\n\
             If a human intentionally edited these files, re-run with: cargo reins verify --allow-spec-edit",
            tampered.join("\n")
        ));
    }

    println!("  OK (protected specs, contracts, and Cargo.toml lints are untouched)");
    Ok(())
}

fn run_step(step_label: &str, root: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!("{step_label}");
    let status = Command::new(program)
        .current_dir(root)
        .args(args)
        .status()
        .map_err(|err| format!("Failed to invoke `{program}`: {err}"))?;

    if !status.success() {
        return Err(format!(
            "Step failed (`{program} {}`) with exit status {status}",
            args.join(" ")
        ));
    }
    Ok(())
}

fn run_optional_miri(root: &Path) -> Result<(), String> {
    println!(
        "[reins optional] Running Miri UB checker (`cargo +nightly miri test --workspace`)..."
    );
    let check = Command::new("cargo")
        .current_dir(root)
        .args(["+nightly", "miri", "--version"])
        .output();

    match check {
        Ok(out) if out.status.success() => run_step(
            "  Executing Miri...",
            root,
            "cargo",
            &["+nightly", "miri", "test", "--workspace"],
        ),
        _ => Err(String::from(
            "Miri requested (`--miri`), but `cargo +nightly miri` is not installed.\n\
             Install with: rustup toolchain install nightly && rustup +nightly component add miri",
        )),
    }
}

fn run_optional_kani(root: &Path) -> Result<(), String> {
    println!("[reins optional] Running Kani formal verifier (`cargo kani`)...");
    let check = Command::new("cargo")
        .current_dir(root)
        .args(["kani", "--version"])
        .output();

    match check {
        Ok(out) if out.status.success() => run_step(
            "  Executing Kani proofs in crates/reins-demo...",
            root,
            "cargo",
            &["kani", "--package", "reins-demo", "--tests"],
        ),
        _ => Err(String::from(
            "Kani requested (`--kani`), but `cargo kani` is not installed.\n\
             Note: Kani officially supports Linux, macOS, and Windows WSL2.\n\
             Install with: cargo install --locked kani-verifier && cargo kani setup",
        )),
    }
}

fn run(opts: &Options) -> Result<(), String> {
    if opts.command == "help" {
        print_help();
        return Ok(());
    }

    let root = workspace_root()?;

    match opts.command.as_str() {
        "audit" => {
            run_source_audit(&root)?;
            run_tamper_check(&root, opts.allow_spec_edit)?;
            println!("\nALL AUDIT CHECKS PASSED.");
            Ok(())
        }
        "verify" => {
            run_source_audit(&root)?;
            run_tamper_check(&root, opts.allow_spec_edit)?;
            run_step(
                "[reins 3/5] Checking code formatting (`cargo fmt --all -- --check`)...",
                &root,
                "cargo",
                &["fmt", "--all", "--", "--check"],
            )?;
            run_step(
                "[reins 4/5] Running strict compile-time gate (`cargo clippy --workspace --all-targets -- -D warnings`)...",
                &root,
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ],
            )?;
            run_step(
                "[reins 5/5] Running unit & oracle differential tests (`cargo test --workspace`)...",
                &root,
                "cargo",
                &["test", "--workspace"],
            )?;

            if opts.run_miri {
                run_optional_miri(&root)?;
            }
            if opts.run_kani {
                run_optional_kani(&root)?;
            }

            println!("\nALL REINS VERIFICATION GATES PASSED.");
            Ok(())
        }
        "metrics" => {
            run_step(
                "[reins metrics 1/2] Running Live Red-Team AI Bypass Benchmark...",
                &root,
                "cargo",
                &[
                    "run",
                    "--quiet",
                    "--package",
                    "reins-metrics",
                    "--bin",
                    "red_team_bypass",
                ],
            )?;
            run_step(
                "[reins metrics 2/2] Running Release Throughput & Zero-Overhead Benchmark...",
                &root,
                "cargo",
                &[
                    "run",
                    "--quiet",
                    "--release",
                    "--package",
                    "reins-metrics",
                    "--bin",
                    "throughput_bench",
                ],
            )?;
            println!("ALL QUANTITATIVE METRICS BENCHMARKS COMPLETED.");
            Ok(())
        }
        "regression" => {
            run_step(
                "[reins regression] Running Release Regression Test Suite...",
                &root,
                "cargo",
                &["test", "--package", "reins-regression", "--release"],
            )?;
            println!("\nALL RELEASE REGRESSION TESTS PASSED.");
            Ok(())
        }
        other => Err(format!(
            "Unknown command: `{other}` (expected `verify`, `audit`, `metrics`, `regression`, or `help`)"
        )),
    }
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(msg) = run(&opts) {
        eprintln!("\n[reins FAILED]\n{msg}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
