//! `cargo-reins` — Cross-platform AI governance supervisor for Rust.
//!
//! Install globally via `cargo install cargo-reins` (or `--git`) and run inside
//! any Rust project (single-crate or workspace) on Windows, macOS, or Linux:
//!
//! - `cargo reins init [--dry-run] [--force]` — Injects `forbid` lints,
//!   `clippy.toml`, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and Agent Skills.
//! - `cargo reins lock` — Generates/updates `reins.lock` (SHA-256 hashes of all
//!   protected files + baseline test inventory). Human-owned via `CODEOWNERS`.
//! - `cargo reins verify [--base <ref>] [--ci] [--allow-spec-edit] [--miri] [--kani]` —
//!   Runs the full 6-gate supervision pipeline (AST source audit, manifest &
//!   rustflags guard, lockfile & git tamper guard, fmt, strict clippy, and
//!   `--include-ignored` tests + test inventory verification).
//! - `cargo reins audit [--base <ref>] [--ci] [--allow-spec-edit]` — Runs gates 1–3 only.
//! - `cargo reins metrics` / `cargo reins regression` — Runs repository benchmarks
//!   or release regression suites when present.

mod audit;
mod config;
mod lock;
mod manifest;

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::audit::run_source_audit;
use crate::config::{ReinsConfig, WorkspaceInfo, cargo_command, discover_workspace};
use crate::lock::{LOCK_FILE_NAME, run_tamper_check, verify_test_inventory, write_lockfile};
use crate::manifest::run_manifest_and_config_guard;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const TMPL_LINTS_PACKAGE: &str = include_str!("../templates/lints_package.toml");
const TMPL_LINTS_WORKSPACE: &str = include_str!("../templates/lints_workspace.toml");
const TMPL_CLIPPY_TOML: &str = include_str!("../templates/clippy.toml");
const TMPL_AGENTS_MD: &str = include_str!("../templates/AGENTS.md");
const TMPL_CLAUDE_MD: &str = include_str!("../templates/CLAUDE.md");
const TMPL_SKILL_MD: &str = include_str!("../templates/SKILL.md");
const TMPL_WORKFLOW_MD: &str = include_str!("../templates/workflow.md");
const TMPL_LINT_CHEATSHEET_MD: &str = include_str!("../templates/lint-cheatsheet.md");

#[derive(Debug, Default)]
struct Options {
    command: String,
    allow_spec_edit: bool,
    ci_mode: bool,
    base_ref: Option<String>,
    dry_run: bool,
    force: bool,
    run_miri: bool,
    run_kani: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut raw_args: Vec<String> = env::args().skip(1).collect();

    // When invoked as `cargo reins <cmd>`, Cargo passes `"reins"` as argv[1].
    if raw_args.first().map(String::as_str) == Some("reins") {
        let _: String = raw_args.remove(0);
    }

    let mut iter = raw_args.into_iter();
    let first = iter.next().unwrap_or_else(|| String::from("verify"));

    if first == "--version" || first == "-V" {
        return Ok(Options {
            command: String::from("version"),
            ..Options::default()
        });
    }
    if first == "--help" || first == "-h" {
        return Ok(Options {
            command: String::from("help"),
            ..Options::default()
        });
    }

    let mut opts = Options {
        command: first,
        ..Options::default()
    };

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--allow-spec-edit" => opts.allow_spec_edit = true,
            "--ci" => opts.ci_mode = true,
            "--base" => {
                let value = iter.next().ok_or_else(|| {
                    String::from("`--base` requires a git ref argument (e.g. `--base origin/main`)")
                })?;
                if value.trim().is_empty() {
                    return Err(String::from("`--base` ref must not be empty"));
                }
                opts.base_ref = Some(value);
            }
            "--dry-run" => opts.dry_run = true,
            "--force" => opts.force = true,
            "--miri" => opts.run_miri = true,
            "--kani" => opts.run_kani = true,
            "--version" | "-V" => {
                opts.command = String::from("version");
            }
            "--help" | "-h" => {
                opts.command = String::from("help");
            }
            other => {
                if let Some(val) = other.strip_prefix("--base=") {
                    if val.trim().is_empty() {
                        return Err(String::from("`--base=` ref must not be empty"));
                    }
                    opts.base_ref = Some(String::from(val));
                } else {
                    return Err(format!(
                        "Unknown argument: `{other}` (run `cargo reins help`)"
                    ));
                }
            }
        }
    }

    Ok(opts)
}

fn print_help() {
    println!(
        "\
cargo-reins {VERSION} — Cross-platform AI governance supervisor for Rust

USAGE:
    cargo reins <COMMAND> [FLAGS]

COMMANDS:
    init          Initialize rust-rattle-reins in the current Rust project:
                    - Appends `forbid` lints to Cargo.toml
                    - Generates clippy.toml, .reins.toml, AGENTS.md, CLAUDE.md, and Agent Skills
    lock          Generate/update `{LOCK_FILE_NAME}` (protected-file SHA-256 hashes + test inventory)
    verify        Run the full 6-gate governance pipeline (default):
                    1) AST anti-cheating source audit (`syn`)
                    2) Manifest lint-inheritance & ancestor `.cargo/config` guard
                    3) Protected-file lock (`{LOCK_FILE_NAME}`) & Git tamper check
                    4) Formatting check (`cargo fmt --all -- --check`)
                    5) Strict compile-time gate (`cargo clippy --all-targets -- -D warnings`)
                    6) Tests with `--include-ignored` + test inventory verification
    audit         Run gates 1–3 only (AST source audit, manifest guard, lock/git tamper check)
    metrics       Run quantitative benchmarks (when `reins-metrics` exists in workspace)
    regression    Run release regression tests (when `reins-regression` exists in workspace)
    help          Show this help message

FLAGS:
    --base <REF>        Also fail if any protected file (or `{LOCK_FILE_NAME}`) changed vs `<REF>...HEAD`
    --ci                CI trust-anchor mode (forbids `--allow-spec-edit`)
    --allow-spec-edit   Local human override permitting edits to protected files (rejected in `--ci`)
    --dry-run           Preview `init` changes without writing files
    --force             Overwrite existing template files during `init`
    --miri              Also run `cargo +nightly miri test` during `verify`
    --kani              Also run `cargo kani` during `verify` (Linux/macOS/WSL2)
    -V, --version       Print version
"
    );
}

fn write_template_file(
    root: &Path,
    rel_path: &str,
    content: &str,
    dry_run: bool,
    force: bool,
) -> Result<(), String> {
    let full = root.join(rel_path);
    if full.exists() && !force {
        println!("  SKIP   {rel_path} (already exists; pass --force to overwrite)");
        return Ok(());
    }

    let action = if full.exists() { "UPDATE" } else { "CREATE" };
    if dry_run {
        println!("  [dry-run] {action} {rel_path}");
        return Ok(());
    }

    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create directory `{}`: {err}", parent.display()))?;
    }
    fs::write(&full, content).map_err(|err| format!("Failed to write `{rel_path}`: {err}"))?;
    println!("  {action} {rel_path}");
    Ok(())
}

fn run_init(ws: &WorkspaceInfo, opts: &Options) -> Result<(), String> {
    let mode_label = if ws.is_workspace {
        "workspace"
    } else {
        "single-crate"
    };
    println!(
        "Initializing rust-rattle-reins in `{}` (detected {mode_label} project with {} member(s))...",
        ws.root.display(),
        ws.members.len()
    );

    // 1. Safely append forbid lints to root Cargo.toml if not already configured.
    let cargo_toml_path = ws.root.join("Cargo.toml");
    let raw_toml = fs::read_to_string(&cargo_toml_path)
        .map_err(|err| format!("Failed to read Cargo.toml: {err}"))?;
    let lint_header = if ws.is_workspace {
        "[workspace.lints"
    } else {
        "[lints"
    };

    if raw_toml.contains(lint_header) {
        println!(
            "  SKIP   Cargo.toml (already contains `{lint_header}`; review manually to ensure `forbid` rules are active)"
        );
    } else {
        let block = if ws.is_workspace {
            TMPL_LINTS_WORKSPACE
        } else {
            TMPL_LINTS_PACKAGE
        };
        if opts.dry_run {
            println!("  [dry-run] APPEND {lint_header}.*] forbid rules -> Cargo.toml");
        } else {
            let mut updated = raw_toml;
            if !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(block);
            fs::write(&cargo_toml_path, updated)
                .map_err(|err| format!("Failed to update Cargo.toml: {err}"))?;
            println!("  UPDATE Cargo.toml (appended `forbid` lints)");
        }
    }

    // 2. Generate .reins.toml (relies on `cargo metadata` auto-discovery for scan_dirs
    //    and built-in mandatory protections for manifests, configs, build.rs, and specs).
    let reins_toml = "\
# rust-rattle-reins project governance configuration
# Protected against silent AI modification by `reins.lock` and `.github/CODEOWNERS`.
#
# By default, `cargo reins` auto-discovers all workspace members via `cargo metadata`
# and protects Cargo.toml (root + all members), .reins.toml, reins.lock, clippy.toml,
# .cargo/config.toml, rust-toolchain.toml, **/build.rs, .github/CODEOWNERS,
# .github/workflows/, and **/spec_*.rs.

protected_file_prefix = \"spec_\"
";

    write_template_file(
        &ws.root,
        "clippy.toml",
        TMPL_CLIPPY_TOML,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        ".reins.toml",
        reins_toml,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        "AGENTS.md",
        TMPL_AGENTS_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        "CLAUDE.md",
        TMPL_CLAUDE_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        "skills/rust-rattle-reins/SKILL.md",
        TMPL_SKILL_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        "skills/rust-rattle-reins/references/workflow.md",
        TMPL_WORKFLOW_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        &ws.root,
        "skills/rust-rattle-reins/references/lint-cheatsheet.md",
        TMPL_LINT_CHEATSHEET_MD,
        opts.dry_run,
        opts.force,
    )?;

    println!("\nNext steps:");
    if ws.is_workspace {
        println!(
            "  1. Ensure each workspace member Cargo.toml includes:\n       [lints]\n       workspace = true"
        );
        println!(
            "  2. Generate the protected-file & test-inventory lockfile:\n       cargo reins lock"
        );
        println!(
            "  3. Commit the baseline & configure CI + CODEOWNERS:\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
        );
        println!("  4. Run the governance pipeline:\n       cargo reins verify");
    } else {
        println!(
            "  1. Generate the protected-file & test-inventory lockfile:\n       cargo reins lock"
        );
        println!(
            "  2. Commit the baseline & configure CI + CODEOWNERS:\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
        );
        println!("  3. Run the governance pipeline:\n       cargo reins verify");
    }

    Ok(())
}

fn run_cargo_step(step_label: &str, root: &Path, args: &[&str]) -> Result<(), String> {
    println!("{step_label}");
    let status = cargo_command(root)
        .args(args)
        .status()
        .map_err(|err| format!("Failed to invoke `cargo`: {err}"))?;

    if !status.success() {
        return Err(format!(
            "Step failed (`cargo {}`) with exit status {status}",
            args.join(" ")
        ));
    }
    Ok(())
}

fn run_optional_miri(ws: &WorkspaceInfo) -> Result<(), String> {
    println!("[reins optional] Running Miri UB checker...");
    let check = cargo_command(&ws.root)
        .args(["+nightly", "miri", "--version"])
        .output();

    match check {
        Ok(out) if out.status.success() => {
            let args: &[&str] = if ws.is_workspace {
                &["+nightly", "miri", "test", "--workspace"]
            } else {
                &["+nightly", "miri", "test"]
            };
            run_cargo_step("  Executing Miri...", &ws.root, args)
        }
        _ => Err(String::from(
            "Miri requested (`--miri`), but `cargo +nightly miri` is not installed.\n\
             Install with: rustup toolchain install nightly && rustup +nightly component add miri",
        )),
    }
}

fn run_optional_kani(ws: &WorkspaceInfo) -> Result<(), String> {
    println!("[reins optional] Running Kani formal verifier (`cargo kani`)...");
    let check = cargo_command(&ws.root).args(["kani", "--version"]).output();

    match check {
        Ok(out) if out.status.success() => {
            let args: &[&str] = if ws.root.join("crates/reins-demo").is_dir() {
                &["kani", "--package", "reins-demo", "--tests"]
            } else {
                &["kani", "--tests"]
            };
            run_cargo_step("  Executing Kani proofs...", &ws.root, args)
        }
        _ => Err(String::from(
            "Kani requested (`--kani`), but `cargo kani` is not installed.\n\
             Note: Kani officially supports Linux, macOS, and Windows WSL2.\n\
             Install with: cargo install --locked kani-verifier && cargo kani setup",
        )),
    }
}

fn resolve_base_ref<'a>(opts: &'a Options, cfg: &'a ReinsConfig) -> Option<&'a str> {
    opts.base_ref.as_deref().or(cfg.base_branch.as_deref())
}

fn run(opts: &Options) -> Result<(), String> {
    match opts.command.as_str() {
        "help" => {
            print_help();
            return Ok(());
        }
        "version" => {
            println!("cargo-reins {VERSION}");
            return Ok(());
        }
        _ => {}
    }

    if opts.ci_mode && opts.allow_spec_edit {
        return Err(String::from(
            "`--allow-spec-edit` is forbidden in `--ci` mode. \
             Human-approved governance changes must be locked with `cargo reins lock` and reviewed via CODEOWNERS.",
        ));
    }

    let ws = discover_workspace()?;

    match opts.command.as_str() {
        "init" => run_init(&ws, opts),
        "lock" => {
            let cfg = ReinsConfig::load(&ws)?;
            let data = write_lockfile(&ws, &cfg)?;
            println!(
                "Updated `{LOCK_FILE_NAME}`: locked {} protected file(s) and {} test(s).",
                data.files.len(),
                data.tests.len()
            );
            println!(
                "NOTE: `{LOCK_FILE_NAME}` is human-owned and must be reviewed via `.github/CODEOWNERS`."
            );
            Ok(())
        }
        "audit" => {
            let cfg = ReinsConfig::load(&ws)?;
            let base = resolve_base_ref(opts, &cfg);
            run_source_audit(&ws.root, &cfg)?;
            run_manifest_and_config_guard(&ws)?;
            let _: Option<lock::LockData> =
                run_tamper_check(&ws.root, &cfg, base, opts.allow_spec_edit)?;
            println!("\nALL AUDIT CHECKS PASSED.");
            Ok(())
        }
        "verify" => {
            let cfg = ReinsConfig::load(&ws)?;
            let base = resolve_base_ref(opts, &cfg);
            run_source_audit(&ws.root, &cfg)?;
            run_manifest_and_config_guard(&ws)?;
            let lock_opt = run_tamper_check(&ws.root, &cfg, base, opts.allow_spec_edit)?;

            run_cargo_step(
                "[reins 4/6] Checking code formatting (`cargo fmt --all -- --check`)...",
                &ws.root,
                &["fmt", "--all", "--", "--check"],
            )?;

            let clippy_args: &[&str] = if ws.is_workspace {
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ]
            } else {
                &["clippy", "--all-targets", "--", "-D", "warnings"]
            };
            run_cargo_step(
                &format!(
                    "[reins 5/6] Running strict compile-time gate (`cargo {}`)...",
                    clippy_args.join(" ")
                ),
                &ws.root,
                clippy_args,
            )?;

            // Gate 6a: Run ALL unit & integration tests INCLUDING `#[ignore]` tests (E2).
            let test_args: &[&str] = if ws.is_workspace {
                &[
                    "test",
                    "--workspace",
                    "--all-targets",
                    "--",
                    "--include-ignored",
                ]
            } else {
                &["test", "--all-targets", "--", "--include-ignored"]
            };
            run_cargo_step(
                &format!(
                    "[reins 6/6] Running tests including ignored (`cargo {}`) & verifying test inventory...",
                    test_args.join(" ")
                ),
                &ws.root,
                test_args,
            )?;

            // Gate 6b: Run doc-tests separately so `rust,ignore` doc snippets aren't mis-executed.
            let doc_args: &[&str] = if ws.is_workspace {
                &["test", "--workspace", "--doc"]
            } else {
                &["test", "--doc"]
            };
            run_cargo_step("  Running doc-tests...", &ws.root, doc_args)?;

            // Gate 6c: Verify no locked tests were deleted or hidden via `#[cfg(any())]` (E2).
            if !opts.allow_spec_edit
                && let Some(ref lock_data) = lock_opt
            {
                verify_test_inventory(&ws, lock_data)?;
            }

            if opts.run_miri {
                run_optional_miri(&ws)?;
            }
            if opts.run_kani {
                run_optional_kani(&ws)?;
            }

            println!("\nALL REINS VERIFICATION GATES PASSED.");
            Ok(())
        }
        "metrics" => {
            if !ws.root.join("tests/metrics/Cargo.toml").is_file() {
                return Err(String::from(
                    "`tests/metrics` package not found in this repository. \
                     Run `cargo reins metrics` inside the `rust-rattle-reins` repository.",
                ));
            }
            run_cargo_step(
                "[reins metrics 1/2] Running Live Red-Team AI Bypass Benchmark...",
                &ws.root,
                &[
                    "run",
                    "--quiet",
                    "--package",
                    "reins-metrics",
                    "--bin",
                    "red_team_bypass",
                ],
            )?;
            run_cargo_step(
                "[reins metrics 2/2] Running Release Throughput & Zero-Overhead Benchmark...",
                &ws.root,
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
            if !ws.root.join("tests/regression/Cargo.toml").is_file() {
                return Err(String::from(
                    "`tests/regression` package not found in this repository. \
                     Run `cargo reins regression` inside the `rust-rattle-reins` repository.",
                ));
            }
            run_cargo_step(
                "[reins regression] Running Release Regression Test Suite...",
                &ws.root,
                &["test", "--package", "reins-regression", "--release"],
            )?;
            println!("\nALL RELEASE REGRESSION TESTS PASSED.");
            Ok(())
        }
        other => Err(format!(
            "Unknown command: `{other}` (expected `init`, `lock`, `verify`, `audit`, `metrics`, `regression`, or `help`)"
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
