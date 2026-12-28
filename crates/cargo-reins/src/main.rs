//! `cargo-reins` — Cross-platform AI governance & tiered assurance supervisor for Rust.
//!
//! Install globally via `cargo install cargo-reins` (or `--git`) and run inside
//! any Rust project (single-crate or workspace) on Windows, macOS, or Linux:
//!
//! - `cargo reins init [--dry-run] [--force]` — Injects `forbid` lints,
//!   `clippy.toml`, `.reins.toml`, `AGENTS.md`, `CLAUDE.md`, and Agent Skills.
//! - `cargo reins lock` — Generates/updates `reins.lock` (SHA-256 hashes of all
//!   protected files + baseline test inventory + baseline Kani harness inventory).
//! - Cargo reins check runs development gates. Verify additionally runs
//!   release checks, configured proofs, coverage, mutants and delivery cases.
//! - `cargo reins audit [--base <ref>] [--ci] [--allow-spec-edit]` — Runs gates 1–3 + L2 static audit.
//! - `cargo reins coverage` — Runs L1 source line/region coverage gate (`cargo-llvm-cov`).
//! - `cargo reins mutants [--in-diff <file>]` — Runs L1 mutation testing gate (`cargo-mutants`).
//! - `cargo reins kani` — Runs L2 Kani formal verification (`cargo kani -Z function-contracts`).
//! - `cargo reins metrics` / `cargo reins regression` — Runs repository benchmarks
//!   or release regression suites when present.

mod acceptance;
mod audit;
mod config;
mod evidence;
mod lock;
mod manifest;
mod metrics_l1;
mod module_review;
mod mutation;
mod scope;
mod specification;
mod verify_l2;
mod verify_l3;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::audit::run_source_audit;
use crate::config::{ReinsConfig, WorkspaceInfo, cargo_command, discover_workspace};
use crate::lock::{
    LOCK_FILE_NAME, run_tamper_check, verify_kani_inventory, verify_test_inventory,
    verify_verus_inventory, write_lockfile,
};
use crate::manifest::run_manifest_and_config_guard;
use crate::metrics_l1::{run_coverage_gate, run_mutants_gate};
use crate::verify_l2::{run_kani_verification, run_l2_contract_coverage_audit};
use crate::verify_l3::{run_l3_verus_coverage_audit, run_verus_verification};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const TMPL_LINTS_PACKAGE: &str = include_str!("../templates/lints_package.toml");
const TMPL_LINTS_WORKSPACE: &str = include_str!("../templates/lints_workspace.toml");
const TMPL_CLIPPY_TOML: &str = include_str!("../templates/clippy.toml");
const TMPL_AGENTS_MD: &str = include_str!("../templates/AGENTS.md");
const TMPL_CLAUDE_MD: &str = include_str!("../templates/CLAUDE.md");
const TMPL_SKILL_MD: &str = include_str!("../templates/SKILL.md");
const TMPL_L0_L3_SETUP_MD: &str = include_str!("../templates/l0-l3-setup-and-zero-check.md");
const TMPL_WORKFLOW_MD: &str = include_str!("../templates/workflow.md");
const TMPL_LINT_CHEATSHEET_MD: &str = include_str!("../templates/lint-cheatsheet.md");

#[derive(Debug, Default)]
struct Options {
    command: String,
    allow_spec_edit: bool,
    ci_mode: bool,
    base_ref: Option<String>,
    in_diff: Option<PathBuf>,
    dry_run: bool,
    force: bool,
    run_miri: bool,
    run_kani: bool,
    run_verus: bool,
    packages: Vec<String>,
    module: Option<PathBuf>,
    proposal: Option<PathBuf>,
    test_filter: Option<String>,
    callers: Vec<String>,
    zh: bool,
    json: bool,
    baseline: Option<PathBuf>,
    run_coverage: bool,
    run_mutants: bool,
    fresh: bool,
    reuse_proof: Option<PathBuf>,
    proof_sha256: Option<String>,
}

fn parse_args(mut raw_args: Vec<String>, zh: bool) -> Result<Options, String> {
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
            zh,
            ..Options::default()
        });
    }

    let mut opts = Options {
        command: first,
        zh,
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
            "--in-diff" => {
                let value = iter.next().ok_or_else(|| {
                    String::from("`--in-diff` requires a path to a unified diff file")
                })?;
                if value.trim().is_empty() {
                    return Err(String::from("`--in-diff` path must not be empty"));
                }
                opts.in_diff = Some(PathBuf::from(value));
            }
            "--fresh" => opts.fresh = true,
            "--reuse-proof" => {
                opts.reuse_proof = Some(iter.next().ok_or("missing trusted report path")?.into())
            }
            "--proof-sha256" => {
                opts.proof_sha256 = Some(iter.next().ok_or("missing trusted digest")?)
            }
            "--dry-run" => opts.dry_run = true,
            "--force" => opts.force = true,
            "--miri" => opts.run_miri = true,
            "--kani" => opts.run_kani = true,
            "--verus" => opts.run_verus = true,
            "--package" | "-p" => opts
                .packages
                .push(iter.next().ok_or("missing package name")?),
            "--module" if opts.module.is_none() => {
                opts.module = Some(iter.next().ok_or("missing module path")?.into())
            }
            "--proposal" if opts.proposal.is_none() => {
                opts.proposal = Some(iter.next().ok_or("missing proposal path")?.into())
            }
            "--test-filter" if opts.test_filter.is_none() => {
                opts.test_filter = Some(
                    iter.next()
                        .filter(|s| !s.trim().is_empty() && !s.starts_with('-'))
                        .ok_or("expected test name")?,
                )
            }
            "--caller" => opts
                .callers
                .push(iter.next().ok_or("missing caller package")?),
            "--baseline" => {
                opts.baseline = Some(iter.next().ok_or("missing independent baseline")?.into())
            }
            "--json" => opts.json = true,
            "--coverage" => opts.run_coverage = true,
            "--mutants" => opts.run_mutants = true,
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
                } else if let Some(val) = other.strip_prefix("--in-diff=") {
                    if val.trim().is_empty() {
                        return Err(String::from("`--in-diff=` path must not be empty"));
                    }
                    opts.in_diff = Some(PathBuf::from(val));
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

impl Options {
    fn tr<'a>(&self, en: &'a str, zh: &'a str) -> &'a str {
        if self.zh { zh } else { en }
    }
}
fn print_help(opts: &Options) {
    if opts.zh {
        println!(
            "cargo-reins {VERSION} · 本地 Rust 验收
用法  cargo reins 命令 --lang zh [选项]
  init       初始化。--dry-run 预览，-p 选择包，--module 路径 预览局部范围
  spec       查看要求、反例和证据缺口。--proposal 文件 比较提案，不修改基线
  inspect    --module 路径 [--test-filter 名称] [--caller 调用包] 局部检查
  doctor     环境诊断        setup      工具安装预览
  check      开发检查        audit      静态审计
  verify     正式验收        report     查看最近报告
  coverage   覆盖率          mutants    变异测试
  kani       有界证明        verus      演绎证明
  bench      测速            compare    对比测速结果
  explore    按预算筛选候选并完整验收      verify --fresh 强制重验
  codegen    检查机器码      regression 回归测试
  metrics    仓库基准        lock       人工批准后更新基线
--json 输出机器可读数据。--baseline 路径 指定独立锁文件。--lang en 查看完整英文选项。"
        );
        return;
    }
    println!(
        "\
cargo-reins {VERSION} — Cross-platform AI governance & tiered assurance supervisor for Rust

USAGE:
    cargo reins <COMMAND> [FLAGS]

COMMANDS:
    init          Initialize rust-rattle-reins in the current Rust project:
                    - Appends `forbid` lints to Cargo.toml
                    - Generates clippy.toml, .reins.toml, AGENTS.md, CLAUDE.md, and Agent Skills
    lock          Generate/update `{LOCK_FILE_NAME}` (protected-file hashes, test, Kani & Verus inventories)
    setup         Preview a pinned toolchain (--level L0..L3, --apply to install)
    bench         Time programs on fixed stdin and exact stdout: PLAN.toml --out FILE
    explore       Screen then verify candidates on held-out examples: PLAN.toml --out FILE
    compare       Compare compatible JSON benchmark reports
    codegen       Inspect one delivered binary: PATH SYMBOL [--require-no-direct-bounds]
    spec          Show requirements and evidence gaps [--proposal FILE] [--json]
    inspect       --module PATH [--test-filter NAME] [--caller PACKAGE] [--json]
                  Local review only. Preview with init --module PATH --dry-run
    doctor        Show required tools, scope and native/WSL execution plan
    verify        Formal local acceptance: check + release + mandatory L1/L2/L3 tools
    report        Read latest attempt and last success, recheck inputs and artifact hashes
    check         Development checks only (no proof or delivery claim):
                    1) AST anti-cheating source audit (`syn`, incl. L2 Kani & L3 Verus guards)
                    2) Manifest lint-inheritance, L3 Verus metadata & `.cargo/config` guard
                    3) Protected-file lock (`{LOCK_FILE_NAME}`) & Git tamper check
                    L2) Static contract & `#[kani::proof_for_contract]` coverage check for L2 crates
                    L3) Static Verus `verus!` & `ensures` coverage check for L3 crates
                    4) Formatting check (`cargo fmt --all -- --check`)
                    5) Strict compile-time gate (`cargo clippy --all-targets -- -D warnings`)
                    6) Tests with `--include-ignored` + test, Kani & Verus inventory verification
    audit         Run static gates only (AST audit, manifest guard, lock/git check, L2/L3 static audits)
    coverage      Run L1 line/region coverage gate via `cargo-llvm-cov`
    mutants       Run L1 mutation testing gate via `cargo-mutants`
    kani          Run L2 Kani formal verification (`cargo kani -Z function-contracts`)
    verus         Run L3 Verus deductive verification (`cargo verus verify -- --no-cheating`)
    metrics       Run quantitative benchmarks (when `reins-metrics` exists in workspace)
    regression    Run release regression tests (when `reins-regression` exists in workspace)
    help          Show this help message

FLAGS:
    --lang en|zh        English by default. Select zh for Chinese summaries
    --package NAME    Repeat on init to select workspace packages
    --module PATH     Preview a local module with init --dry-run
    --baseline PATH   Independently stored copy of the approved reins.lock (verify)
    --fresh           Force a new verification (default)
    --reuse-proof PATH --proof-sha256 SHA   Pin a trusted external receipt for identical proof inputs
    --json            Machine-readable doctor, verify or report
    --base <REF>        Also fail if any protected file (or `{LOCK_FILE_NAME}`) changed vs `<REF>...HEAD`
    --ci                CI trust-anchor mode (forbids `--allow-spec-edit`)
    --allow-spec-edit   Local human override permitting edits to protected files (rejected in `--ci`)
    --dry-run           Preview `init` changes without writing files
    --force             Overwrite existing template files during `init`
    --coverage          Also run `cargo-llvm-cov` L1 coverage gate during `verify`
    --mutants           Also run `cargo-mutants` L1 mutation testing gate during `verify`
    --in-diff <FILE>    Scope `mutants` to changes in `<FILE>`
    --miri              Also run `cargo +nightly miri test` during `verify`
    --kani              Also run `cargo kani -Z function-contracts` during `verify` (Linux/macOS/WSL2)
    --verus             Also run `cargo verus verify -- --no-cheating` during `verify` (L3 crates)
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

    // 2. Generate .reins.toml with tiered L0–L3 assurance documentation.
    let reins_toml = "\
# rust-rattle-reins project governance configuration
# Protected against silent AI modification by `reins.lock` and `.github/CODEOWNERS`.
#
# By default, `cargo reins` auto-discovers all workspace members via `cargo metadata`
# and protects Cargo.toml (root + all members), .reins.toml, reins.lock, clippy.toml,
# mutants.toml, .cargo/config.toml, rust-toolchain.toml, **/build.rs,
# .github/CODEOWNERS, .github/workflows/, and **/spec_*.rs.

protected_file_prefix = \"spec_\"

# Per-crate Assurance Levels (unlisted crates default to \"L0\"):
# - \"L0\": Hardened compile-time guardrail + AST/lock/CI supervision
# - \"L1\": L0 + Plain Oracle / Bolero property testing + coverage & mutation gates
# - \"L2\": L1 + Kani function contracts (`#[reins::requires]`/`#[reins::ensures]`)
#         with `#[kani::proof_for_contract]` coverage enforcement
# - \"L3\": L1 + Verus unbounded deductive proofs (`verus!`, `--no-cheating`,
#         static `check_api_safety` guard) for small critical kernels
# [levels]
# my-core-crate = \"L2\"
# my-verus-kernel = \"L3\"

[l1]
min_line_coverage = 85.0
min_region_coverage = 80.0
min_mutation_score = 80.0
mutants_exclude_spec = true

[l2]
require_pub_fn_contracts = true
min_contract_coverage = 100.0

[l3]
require_pub_fn_specs = true
min_verified_coverage = 100.0
forbid_trusted_in_non_spec = true
check_api_safety = true
# Relax ONLY Verus-proved indexing_slicing + arithmetic_side_effects in L3 crates.
# Keep `allow_proved_unsafe = false` (unsafe_code = \"forbid\") and use `reins-proved-ops`
# inside `verus! { ... }` for L3+ Rattle-grade zero-bounds-check speed (`P3-G`).
allow_proved_indexing_arithmetic = false
allow_proved_unsafe = false
also_require_kani = false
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
        &format!("{}{reins_toml}", scope::header(&opts.packages)?),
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
        "skills/rust-rattle-reins/references/l0-l3-setup-and-zero-check.md",
        TMPL_L0_L3_SETUP_MD,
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

    write_template_file(
        &ws.root,
        "skills/rust-rattle-reins/references/local-delivery.md",
        include_str!("../templates/local-delivery.md"),
        opts.dry_run,
        opts.force,
    )?;
    for (name, content) in [
        (
            "performance.md",
            include_str!("../templates/performance.md"),
        ),
        (
            "performance.zh-CN.md",
            include_str!("../templates/performance.zh-CN.md"),
        ),
        ("acceptance.md", include_str!("../templates/acceptance.md")),
        (
            "acceptance.zh-CN.md",
            include_str!("../templates/acceptance.zh-CN.md"),
        ),
        (
            "local-delivery.zh-CN.md",
            include_str!("../templates/local-delivery.zh-CN.md"),
        ),
        (
            "workflow.zh-CN.md",
            include_str!("../templates/workflow.zh-CN.md"),
        ),
        (
            "l0-l3-setup-and-zero-check.zh-CN.md",
            include_str!("../templates/l0-l3-setup-and-zero-check.zh-CN.md"),
        ),
        (
            "lint-cheatsheet.zh-CN.md",
            include_str!("../templates/lint-cheatsheet.zh-CN.md"),
        ),
    ] {
        write_template_file(
            &ws.root,
            &format!("skills/rust-rattle-reins/references/{name}"),
            content,
            opts.dry_run,
            opts.force,
        )?;
    }
    for (name, content) in [
        (
            "AGENTS.zh-CN.md",
            include_str!("../templates/AGENTS.zh-CN.md"),
        ),
        (
            "CLAUDE.zh-CN.md",
            include_str!("../templates/CLAUDE.zh-CN.md"),
        ),
        (
            "skills/rust-rattle-reins/SKILL.zh-CN.md",
            include_str!("../templates/SKILL.zh-CN.md"),
        ),
    ] {
        write_template_file(&ws.root, name, content, opts.dry_run, opts.force)?;
    }
    if opts.zh {
        println!(
            "下一步：核对已选范围和每个包的编译限制，按指南拟定验收规格。由人确认要求和基线后运行 cargo reins lock，提交基线，再运行 cargo reins verify --lang zh。"
        );
        return Ok(());
    }
    println!("\nNext steps:");
    if ws.is_workspace {
        println!(
            "  1. Ensure each workspace member Cargo.toml includes:\n       [lints]\n       workspace = true"
        );
        println!(
            "  2. Generate the protected-file, test & Kani harness lockfile:\n       cargo reins lock"
        );
        println!(
            "  3. Commit the approved baseline (remote CI optional):\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
        );
        println!("  4. Run the governance pipeline:\n       cargo reins verify");
    } else {
        println!(
            "  1. Generate the protected-file, test & Kani harness lockfile:\n       cargo reins lock"
        );
        println!(
            "  2. Commit the approved baseline (remote CI optional):\n       git add -A && git commit -m \"chore: initialize rust-rattle-reins\""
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

fn run_optional_miri(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    println!("[reins optional] Running Miri UB checker...");
    let check = cargo_command(&ws.root)
        .args(["+nightly", "miri", "--version"])
        .output();

    match check {
        Ok(out) if out.status.success() => {
            let l1_crates = cfg.crates_at_least(ws, config::AssuranceLevel::L1);
            if !l1_crates.is_empty() {
                for member in l1_crates {
                    run_cargo_step(
                        &format!("  Executing Miri on `{}`...", member.name),
                        &ws.root,
                        &["+nightly", "miri", "test", "--package", &member.name],
                    )?;
                }
                Ok(())
            } else {
                let args: &[&str] = if ws.is_workspace {
                    &["+nightly", "miri", "test", "--workspace"]
                } else {
                    &["+nightly", "miri", "test"]
                };
                run_cargo_step("  Executing Miri...", &ws.root, args)
            }
        }
        _ => Err(String::from(
            "Miri requested (`--miri`), but `cargo +nightly miri` is not installed.\n\
             Install with: rustup toolchain install nightly && rustup +nightly component add miri",
        )),
    }
}

fn resolve_base_ref<'a>(opts: &'a Options, cfg: &'a ReinsConfig) -> Option<&'a str> {
    opts.base_ref.as_deref().or(cfg.base_branch.as_deref())
}

fn run(opts: &Options) -> Result<(), String> {
    match opts.command.as_str() {
        "help" => {
            print_help(opts);
            return Ok(());
        }
        "version" => {
            println!("cargo-reins {VERSION}");
            return Ok(());
        }
        _ => {}
    }

    if (opts.reuse_proof.is_some() || opts.proof_sha256.is_some() || opts.fresh)
        && (opts.command != "verify"
            || opts.reuse_proof.is_some() != opts.proof_sha256.is_some()
            || (opts.ci_mode || opts.fresh) && opts.reuse_proof.is_some())
    {
        return Err("verify expects --fresh or a trusted --reuse-proof PATH --proof-sha256 SHA pair outside CI".into());
    }
    if opts.command == "verify" && (opts.allow_spec_edit || opts.in_diff.is_some()) {
        return Err("verify cannot override the acceptance baseline or scope".into());
    }
    if opts.ci_mode && opts.allow_spec_edit {
        return Err(String::from(
            "`--allow-spec-edit` is forbidden in `--ci` mode. \
             Human-approved governance changes must be locked with `cargo reins lock` and reviewed via CODEOWNERS.",
        ));
    }

    if opts.proposal.is_some() && opts.command != "spec" {
        return Err("--proposal is only valid for spec".into());
    }
    if (opts.test_filter.is_some() || !opts.callers.is_empty()) && opts.command != "inspect" {
        return Err("--test-filter and --caller require inspect".into());
    }
    let mut ws = discover_workspace()?;
    if opts.command == "init" {
        return scope::init(&mut ws, opts);
    }
    if opts.command == "inspect" {
        return module_review::run(&ws, opts);
    }
    if !opts.packages.is_empty() || opts.module.is_some() {
        return Err("Scope changes are only accepted at init".into());
    }
    let excluded = scope::select(&mut ws)?;
    if opts.command == "spec" {
        return specification::review(&ws, opts);
    }
    if matches!(opts.command.as_str(), "doctor" | "verify" | "report") {
        return acceptance::run(&ws, &excluded, opts);
    }

    match opts.command.as_str() {
        "lock" => {
            let cfg = ReinsConfig::load(&ws)?;
            let data = write_lockfile(&ws, &cfg)?;
            println!(
                "Updated `{LOCK_FILE_NAME}`: locked {} protected file(s), {} test(s), {} Kani harness(es), and {} Verus L3 item(s).",
                data.files.len(),
                data.tests.len(),
                data.kani_harnesses.len(),
                data.verus_items.len()
            );
            println!(
                "NOTE: `{LOCK_FILE_NAME}` is human-owned and must be reviewed via `.github/CODEOWNERS`."
            );
            Ok(())
        }
        "audit" => {
            let cfg = ReinsConfig::load(&ws)?;
            let base = resolve_base_ref(opts, &cfg);
            run_source_audit(&ws, &cfg)?;
            run_manifest_and_config_guard(&ws, &cfg)?;
            let lock_opt = run_tamper_check(&ws.root, &cfg, base, opts.allow_spec_edit)?;
            run_l2_contract_coverage_audit(&ws, &cfg)?;
            run_l3_verus_coverage_audit(&ws, &cfg)?;
            specification::check(&ws, &cfg)?;
            if !opts.allow_spec_edit
                && let Some(ref lock_data) = lock_opt
            {
                verify_kani_inventory(&ws, lock_data)?;
                verify_verus_inventory(&ws, &cfg, lock_data)?;
            }
            println!("\nALL AUDIT CHECKS PASSED.");
            Ok(())
        }
        "coverage" => {
            let cfg = ReinsConfig::load(&ws)?;
            run_coverage_gate(&ws, &cfg)?;
            println!("\nL1 COVERAGE GATE PASSED.");
            Ok(())
        }
        "mutants" => {
            let cfg = ReinsConfig::load(&ws)?;
            run_mutants_gate(&ws, &cfg, opts.in_diff.as_deref())?;
            println!("\nL1 MUTATION TESTING GATE PASSED.");
            Ok(())
        }
        "kani" => {
            let cfg = ReinsConfig::load(&ws)?;
            run_l2_contract_coverage_audit(&ws, &cfg)?;
            run_kani_verification(&ws, &cfg)?;
            println!("\nL2 KANI FORMAL VERIFICATION PASSED.");
            Ok(())
        }
        "verus" => {
            let cfg = ReinsConfig::load(&ws)?;
            run_source_audit(&ws, &cfg)?;
            run_manifest_and_config_guard(&ws, &cfg)?;
            run_l3_verus_coverage_audit(&ws, &cfg)?;
            run_verus_verification(&ws, &cfg)?;
            println!("\nL3 VERUS DEDUCTIVE VERIFICATION PASSED.");
            Ok(())
        }
        "release-check" => scope::development(&ws, true),
        "check" => {
            let cfg = ReinsConfig::load(&ws)?;
            let base = resolve_base_ref(opts, &cfg);
            run_source_audit(&ws, &cfg)?;
            run_manifest_and_config_guard(&ws, &cfg)?;
            let lock_opt = run_tamper_check(&ws.root, &cfg, base, opts.allow_spec_edit)?;
            run_l2_contract_coverage_audit(&ws, &cfg)?;
            run_l3_verus_coverage_audit(&ws, &cfg)?;

            specification::check(&ws, &cfg)?;
            scope::development(&ws, false)?;
            // Gate 6c: Verify no locked tests, Kani harnesses, or Verus L3 items disappeared (E2 / P2-C / P3-C).
            if !opts.allow_spec_edit
                && let Some(ref lock_data) = lock_opt
            {
                verify_test_inventory(&ws, lock_data)?;
                verify_kani_inventory(&ws, lock_data)?;
                verify_verus_inventory(&ws, &cfg, lock_data)?;
            }

            if opts.run_coverage {
                run_coverage_gate(&ws, &cfg)?;
            }
            if opts.run_mutants {
                run_mutants_gate(&ws, &cfg, opts.in_diff.as_deref())?;
            }
            if opts.run_miri {
                run_optional_miri(&ws, &cfg)?;
            }
            if opts.run_kani {
                run_kani_verification(&ws, &cfg)?;
            }
            if opts.run_verus {
                run_verus_verification(&ws, &cfg)?;
            }

            println!(
                "{}",
                opts.tr(
                    "Development checks passed. No formal acceptance.",
                    "开发检查通过，尚未正式验收。"
                )
            );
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
            "Unknown command: `{other}` (expected `init`, `lock`, `verify`, `audit`, `coverage`, `mutants`, `kani`, `verus`, `metrics`, `regression`, or `help`)"
        )),
    }
}

fn main() -> ExitCode {
    let mut raw: Vec<_> = env::args().skip(1).collect();
    let mut zh = false;
    if let Some(i) = raw
        .iter()
        .position(|s| s == "--lang" || s.starts_with("--lang="))
    {
        let lang = raw.remove(i);
        let value = if lang == "--lang" && i < raw.len() {
            raw.remove(i)
        } else {
            lang.trim_start_matches("--lang=").to_owned()
        };
        match value.as_str() {
            "zh" | "zh-CN" => zh = true,
            "en" => {}
            _ => {
                eprintln!("Expected --lang en or --lang zh");
                return ExitCode::FAILURE;
            }
        }
    }
    let mut args = raw.iter().peekable();
    if args.peek().is_some_and(|a| *a == "reins") {
        args.next();
    }
    if args.peek().is_some_and(|a| {
        matches!(
            a.as_str(),
            "setup" | "bench" | "explore" | "compare" | "codegen"
        )
    }) {
        let action = args.peek().map_or("", |s| s.as_str());
        let mut cmd = evidence::python(action);
        if let Ok(exe) = std::env::current_exe() {
            cmd.env("REINS_SUPERVISOR", exe);
        } else {
            return ExitCode::from(2);
        }
        return match cmd.args(args).status() {
            Ok(status) => ExitCode::from(
                status
                    .code()
                    .and_then(|c| u8::try_from(c).ok())
                    .unwrap_or(2),
            ),
            Err(e) => {
                eprintln!("Python 3.11+ required for these optional tools: {e}");
                ExitCode::from(2)
            }
        };
    }
    let opts = match parse_args(raw, zh) {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(msg) = run(&opts) {
        let incomplete = msg.starts_with("incomplete");
        let label = if incomplete {
            opts.tr("INCOMPLETE", "未完成")
        } else {
            opts.tr("FAILED", "失败")
        };
        let detail = msg
            .strip_prefix("incomplete ")
            .or_else(|| msg.strip_prefix("failed "))
            .unwrap_or(&msg);
        eprintln!("\n[reins {label}]\n{detail}");
        return if incomplete {
            ExitCode::from(2)
        } else {
            ExitCode::FAILURE
        };
    }

    ExitCode::SUCCESS
}
