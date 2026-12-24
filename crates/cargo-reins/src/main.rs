//! `cargo-reins` — Cross-platform compile-time AI governance supervisor for Rust.
//!
//! Install globally via `cargo install cargo-reins` (or `--git`) and run inside
//! any Rust project (single-crate or workspace) on Windows, macOS, or Linux:
//!
//! - `cargo reins init [--dry-run] [--force]` — Injects un-bypassable `forbid`
//!   lints, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and Agent Skills.
//! - `cargo reins verify [--allow-spec-edit] [--miri] [--kani]` — Runs the full
//!   5-gate AI supervision pipeline (anti-cheating source audit, git tamper guard,
//!   formatting, strict `clippy`, and `cargo test`).
//! - `cargo reins audit [--allow-spec-edit]` — Runs source & tamper checks only.
//! - `cargo reins metrics` / `cargo reins regression` — Runs workspace benchmarks
//!   or release regression suites when present in the repository.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const TMPL_LINTS_PACKAGE: &str = include_str!("../templates/lints_package.toml");
const TMPL_LINTS_WORKSPACE: &str = include_str!("../templates/lints_workspace.toml");
const TMPL_AGENTS_MD: &str = include_str!("../templates/AGENTS.md");
const TMPL_CLAUDE_MD: &str = include_str!("../templates/CLAUDE.md");
const TMPL_SKILL_MD: &str = include_str!("../templates/SKILL.md");
const TMPL_WORKFLOW_MD: &str = include_str!("../templates/workflow.md");
const TMPL_LINT_CHEATSHEET_MD: &str = include_str!("../templates/lint-cheatsheet.md");

/// Patterns that indicate an AI agent trying to bypass compile-time reins
/// inside governed Rust source files.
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

#[derive(Debug)]
struct ReinsConfig {
    scan_dirs: Vec<String>,
    protected_paths: Vec<String>,
    protected_file_prefix: String,
}

impl ReinsConfig {
    fn default_for(root: &Path, is_workspace: bool) -> Self {
        let scan_dirs = if root.join("crates").is_dir() {
            vec![String::from("crates")]
        } else if is_workspace {
            vec![
                String::from("crates"),
                String::from("src"),
                String::from("tests"),
            ]
        } else {
            vec![String::from("src"), String::from("tests")]
        };

        let protected_paths = vec![
            String::from("Cargo.toml"),
            String::from(".reins.toml"),
            String::from(".cargo/config.toml"),
            String::from("crates/reins-contracts/"),
            String::from("crates/cargo-reins/"),
            String::from("tests/regression/"),
        ];

        Self {
            scan_dirs,
            protected_paths,
            protected_file_prefix: String::from("spec_"),
        }
    }

    fn load(root: &Path, is_workspace: bool) -> Result<Self, String> {
        let mut cfg = Self::default_for(root, is_workspace);
        let cfg_path = root.join(".reins.toml");
        if !cfg_path.is_file() {
            return Ok(cfg);
        }

        let content = fs::read_to_string(&cfg_path)
            .map_err(|err| format!("Failed to read `{}`: {err}", cfg_path.display()))?;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim();
            let val = raw_val.trim();

            match key {
                "scan_dirs" => {
                    if let Some(items) = parse_toml_string_array(val) {
                        cfg.scan_dirs = items;
                    }
                }
                "protected_paths" => {
                    if let Some(items) = parse_toml_string_array(val) {
                        cfg.protected_paths = items;
                    }
                }
                "protected_file_prefix" => {
                    if let Some(s) = parse_toml_string(val) {
                        cfg.protected_file_prefix = s;
                    }
                }
                _ => {}
            }
        }

        Ok(cfg)
    }

    fn is_protected_path(&self, rel_path: &str) -> bool {
        let norm = rel_path.replace('\\', "/");
        for rule in &self.protected_paths {
            let norm_rule = rule.replace('\\', "/");
            if norm_rule.ends_with('/') {
                if norm.starts_with(&norm_rule) {
                    return true;
                }
            } else if norm == norm_rule {
                return true;
            }
        }

        if !self.protected_file_prefix.is_empty()
            && let Some(file_name) = Path::new(&norm).file_name().and_then(|n| n.to_str())
            && file_name.starts_with(&self.protected_file_prefix)
            && file_name.ends_with(".rs")
        {
            return true;
        }
        false
    }
}

fn parse_toml_string(val: &str) -> Option<String> {
    let trimmed = val.trim();
    let inner = trimmed.strip_prefix('"')?.strip_suffix('"')?;
    Some(String::from(inner))
}

fn parse_toml_string_array(val: &str) -> Option<Vec<String>> {
    let trimmed = val.trim();
    let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?;
    let mut out = Vec::new();
    for part in inner.split(',') {
        let item = part.trim();
        if item.is_empty() {
            continue;
        }
        if let Some(s) = parse_toml_string(item) {
            out.push(s);
        }
    }
    Some(out)
}

#[derive(Debug, Default)]
struct Options {
    command: String,
    allow_spec_edit: bool,
    dry_run: bool,
    force: bool,
    run_miri: bool,
    run_kani: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut raw_args: Vec<String> = env::args().skip(1).collect();

    // When invoked as `cargo reins <cmd>`, Cargo passes `"reins"` as argv[1].
    if raw_args.first().map(String::as_str) == Some("reins") {
        let _ = raw_args.remove(0);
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

    for arg in iter {
        match arg.as_str() {
            "--allow-spec-edit" => opts.allow_spec_edit = true,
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
cargo-reins {VERSION} — Cross-platform compile-time AI governance supervisor for Rust

USAGE:
    cargo reins <COMMAND> [FLAGS]

COMMANDS:
    init          Initialize rust-rattle-reins in the current Rust project:
                    - Appends un-bypassable `forbid` lints to Cargo.toml
                    - Generates .reins.toml, AGENTS.md, CLAUDE.md, and skills/rust-rattle-reins/
    verify        Run the full 5-gate governance pipeline (default):
                    1) Anti-cheating source audit
                    2) Protected spec/lint tamper check (via git)
                    3) Formatting check (`cargo fmt --all -- --check`)
                    4) Strict compile-time gate (`cargo clippy --all-targets -- -D warnings`)
                    5) Unit & oracle differential tests (`cargo test`)
    audit         Run only the anti-cheating source & git tamper checks
    metrics       Run quantitative benchmarks (when `reins-metrics` exists in workspace)
    regression    Run release regression tests (when `reins-regression` exists in workspace)
    help          Show this help message

FLAGS:
    --dry-run           Preview `init` changes without writing files
    --force             Overwrite existing template files during `init`
    --allow-spec-edit   Permit modifications to protected spec/lint files (human-approved)
    --miri              Also run `cargo +nightly miri test` during `verify`
    --kani              Also run `cargo kani` during `verify` (Linux/macOS/WSL2)
    -V, --version       Print version
"
    );
}

fn is_workspace_manifest(manifest_path: &Path) -> bool {
    fs::read_to_string(manifest_path)
        .map(|s| s.lines().any(|line| line.trim() == "[workspace]"))
        .unwrap_or(false)
}

/// Walks up from the current working directory to locate the project root
/// (preferring a workspace root if present, otherwise the nearest Cargo.toml).
fn find_project_root() -> Result<(PathBuf, bool), String> {
    let cwd = env::current_dir()
        .map_err(|err| format!("Failed to read current working directory: {err}"))?;

    let mut cur: Option<&Path> = Some(cwd.as_path());
    let mut nearest_pkg: Option<PathBuf> = None;
    let mut workspace_root: Option<PathBuf> = None;

    while let Some(dir) = cur {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() {
            if nearest_pkg.is_none() {
                nearest_pkg = Some(dir.to_path_buf());
            }
            if is_workspace_manifest(&candidate) {
                workspace_root = Some(dir.to_path_buf());
            }
        }
        cur = dir.parent();
    }

    if let Some(ws) = workspace_root {
        Ok((ws, true))
    } else if let Some(pkg) = nearest_pkg {
        Ok((pkg, false))
    } else {
        Err(format!(
            "No `Cargo.toml` found in `{}` or any parent directory. Run inside a Rust project.",
            cwd.display()
        ))
    }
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

fn run_init(root: &Path, is_workspace: bool, opts: &Options) -> Result<(), String> {
    let mode_label = if is_workspace {
        "workspace"
    } else {
        "single-crate"
    };
    println!(
        "Initializing rust-rattle-reins in `{}` (detected {mode_label} project)...",
        root.display()
    );

    // 1. Safely append forbid lints to Cargo.toml if not already configured.
    let cargo_toml_path = root.join("Cargo.toml");
    let raw_toml = fs::read_to_string(&cargo_toml_path)
        .map_err(|err| format!("Failed to read Cargo.toml: {err}"))?;
    let lint_header = if is_workspace {
        "[workspace.lints"
    } else {
        "[lints"
    };

    if raw_toml.contains(lint_header) {
        println!(
            "  SKIP   Cargo.toml (already contains `{lint_header}`; review manually to ensure `forbid` rules are active)"
        );
    } else {
        let block = if is_workspace {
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
            println!("  UPDATE Cargo.toml (appended un-bypassable `forbid` lints)");
        }
    }

    // 2. Generate .reins.toml tailored to project layout.
    let scan_line = if is_workspace && root.join("crates").is_dir() {
        "scan_dirs = [\"crates\"]"
    } else if is_workspace {
        "scan_dirs = [\"crates\", \"src\", \"tests\"]"
    } else {
        "scan_dirs = [\"src\", \"tests\"]"
    };
    let reins_toml = format!(
        "\
# rust-rattle-reins project governance configuration
# Protected against silent AI modification by `cargo reins verify`.

{scan_line}
protected_paths = [\"Cargo.toml\", \".reins.toml\"]
protected_file_prefix = \"spec_\"
"
    );

    write_template_file(root, ".reins.toml", &reins_toml, opts.dry_run, opts.force)?;
    write_template_file(root, "AGENTS.md", TMPL_AGENTS_MD, opts.dry_run, opts.force)?;
    write_template_file(root, "CLAUDE.md", TMPL_CLAUDE_MD, opts.dry_run, opts.force)?;
    write_template_file(
        root,
        "skills/rust-rattle-reins/SKILL.md",
        TMPL_SKILL_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        root,
        "skills/rust-rattle-reins/references/workflow.md",
        TMPL_WORKFLOW_MD,
        opts.dry_run,
        opts.force,
    )?;
    write_template_file(
        root,
        "skills/rust-rattle-reins/references/lint-cheatsheet.md",
        TMPL_LINT_CHEATSHEET_MD,
        opts.dry_run,
        opts.force,
    )?;

    println!("\nNext steps:");
    if is_workspace {
        println!(
            "  1. Ensure each workspace member Cargo.toml includes:\n       [lints]\n       workspace = true"
        );
        println!(
            "  2. Commit the baseline so tamper protection activates:\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
        );
        println!("  3. Run the governance pipeline:\n       cargo reins verify");
    } else {
        println!(
            "  1. Commit the baseline so tamper protection activates:\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
        );
        println!("  2. Run the governance pipeline:\n       cargo reins verify");
    }

    Ok(())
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

fn run_source_audit(root: &Path, cfg: &ReinsConfig) -> Result<(), String> {
    println!(
        "[reins 1/5] Auditing governed sources ({}) for anti-cheating violations...",
        cfg.scan_dirs.join(", ")
    );
    let mut rs_files = Vec::new();
    for rel_dir in &cfg.scan_dirs {
        collect_rs_files(&root.join(rel_dir), &mut rs_files)?;
    }
    rs_files.sort();
    rs_files.dedup();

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

fn run_tamper_check(root: &Path, cfg: &ReinsConfig, allow_spec_edit: bool) -> Result<(), String> {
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
        if let Some(rest) = line.get(3..) {
            let trimmed = rest.trim().trim_matches('"');
            let target = trimmed
                .split(" -> ")
                .last()
                .unwrap_or(trimmed)
                .trim_matches('"');
            if cfg.is_protected_path(target) {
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

fn run_optional_miri(root: &Path, is_workspace: bool) -> Result<(), String> {
    println!("[reins optional] Running Miri UB checker...");
    let check = Command::new("cargo")
        .current_dir(root)
        .args(["+nightly", "miri", "--version"])
        .output();

    match check {
        Ok(out) if out.status.success() => {
            let args: &[&str] = if is_workspace {
                &["+nightly", "miri", "test", "--workspace"]
            } else {
                &["+nightly", "miri", "test"]
            };
            run_step("  Executing Miri...", root, "cargo", args)
        }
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
        Ok(out) if out.status.success() => {
            let args: &[&str] = if root.join("crates/reins-demo").is_dir() {
                &["kani", "--package", "reins-demo", "--tests"]
            } else {
                &["kani", "--tests"]
            };
            run_step("  Executing Kani proofs...", root, "cargo", args)
        }
        _ => Err(String::from(
            "Kani requested (`--kani`), but `cargo kani` is not installed.\n\
             Note: Kani officially supports Linux, macOS, and Windows WSL2.\n\
             Install with: cargo install --locked kani-verifier && cargo kani setup",
        )),
    }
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

    let (root, is_workspace) = find_project_root()?;

    match opts.command.as_str() {
        "init" => run_init(&root, is_workspace, opts),
        "audit" => {
            let cfg = ReinsConfig::load(&root, is_workspace)?;
            run_source_audit(&root, &cfg)?;
            run_tamper_check(&root, &cfg, opts.allow_spec_edit)?;
            println!("\nALL AUDIT CHECKS PASSED.");
            Ok(())
        }
        "verify" => {
            let cfg = ReinsConfig::load(&root, is_workspace)?;
            run_source_audit(&root, &cfg)?;
            run_tamper_check(&root, &cfg, opts.allow_spec_edit)?;
            run_step(
                "[reins 3/5] Checking code formatting (`cargo fmt --all -- --check`)...",
                &root,
                "cargo",
                &["fmt", "--all", "--", "--check"],
            )?;

            let clippy_args: &[&str] = if is_workspace {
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
            run_step(
                &format!(
                    "[reins 4/5] Running strict compile-time gate (`cargo {}`)...",
                    clippy_args.join(" ")
                ),
                &root,
                "cargo",
                clippy_args,
            )?;

            let test_args: &[&str] = if is_workspace {
                &["test", "--workspace"]
            } else {
                &["test"]
            };
            run_step(
                &format!(
                    "[reins 5/5] Running unit & oracle differential tests (`cargo {}`)...",
                    test_args.join(" ")
                ),
                &root,
                "cargo",
                test_args,
            )?;

            if opts.run_miri {
                run_optional_miri(&root, is_workspace)?;
            }
            if opts.run_kani {
                run_optional_kani(&root)?;
            }

            println!("\nALL REINS VERIFICATION GATES PASSED.");
            Ok(())
        }
        "metrics" => {
            if !root.join("tests/metrics/Cargo.toml").is_file() {
                return Err(String::from(
                    "`tests/metrics` package not found in this repository. \
                     Run `cargo reins metrics` inside the `rust-rattle-reins` repository.",
                ));
            }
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
            if !root.join("tests/regression/Cargo.toml").is_file() {
                return Err(String::from(
                    "`tests/regression` package not found in this repository. \
                     Run `cargo reins regression` inside the `rust-rattle-reins` repository.",
                ));
            }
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
            "Unknown command: `{other}` (expected `init`, `verify`, `audit`, `metrics`, `regression`, or `help`)"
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
