//! Accept the configured scope, never infer a proof from a static inventory.
use crate::{
    Options, ReinsConfig, WorkspaceInfo,
    config::{AssuranceLevel, cargo_command},
    scope, verify_l3,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) trait Fields {
    fn field(&self, key: &str) -> &Value;
    fn slot(&mut self, key: &str) -> Result<&mut Value, String>;
}
impl Fields for Value {
    fn field(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&Value::Null)
    }
    fn slot(&mut self, key: &str) -> Result<&mut Value, String> {
        Ok(self
            .as_object_mut()
            .ok_or("invalid report object")?
            .entry(key)
            .or_insert(Value::Null))
    }
}
mod proof_cache;
type Inputs = BTreeMap<String, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(crate) fn hash(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h).map_err(err)?;
    Ok(format!("{:x}", h.finalize()))
}
fn inputs(root: &Path) -> Result<Inputs, String> {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            ".",
        ])
        .output()
        .map_err(err)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let mut files = Inputs::new();
    for name in std::str::from_utf8(&out.stdout)
        .map_err(err)?
        .split('\0')
        .filter(|s| !s.is_empty() && !s.starts_with("target/"))
        .chain(["Cargo.lock", "reins.lock", ".reins.toml"])
    {
        let path = root.join(name);
        if path.is_symlink() {
            return Err(format!("Unsupported snapshot symlink: {name}"));
        }
        if path.is_file() {
            files.insert(name.to_owned(), hash(&path)?);
        }
    }
    if !files.contains_key("Cargo.toml") {
        return Err("No Cargo.toml in Git snapshot".into());
    }
    Ok(files)
}

fn fingerprint(files: &Inputs) -> Result<String, String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(files).map_err(err)?)
    ))
}

fn plan(ws: &WorkspaceInfo, cfg: &ReinsConfig, opts: &Options) -> Vec<&'static str> {
    let mut gates = vec!["check", "release-check"];
    let l1 = cfg.crates_at_least(ws, AssuranceLevel::L1);
    if opts.run_coverage || !l1.is_empty() {
        gates.push("coverage");
    }
    if opts.run_kani || !cfg.crates_for_l2_kani(ws).is_empty() {
        gates.push("kani");
    }
    if opts.run_verus || !cfg.crates_for_l3_verus(ws).is_empty() {
        gates.push("verus");
    }
    if opts.run_mutants
        || l1
            .iter()
            .any(|m| cfg.level_for(&m.name) != AssuranceLevel::L3)
    {
        gates.push("mutants");
    }
    gates
}

fn linux(gate: &str) -> bool {
    cfg!(windows)
        && (gate == "kani"
            || (matches!(gate, "coverage" | "mutants")
                && (cfg!(target_env = "gnu") || env::var_os("REINS_WSL").is_some())))
}

fn wsl(root: &Path, gate: &str, inputs: Option<&Inputs>) -> Result<Output, String> {
    let dir = root
        .join("target/reins")
        .join(format!("bridge-{}-{gate}", std::process::id()));
    fs::create_dir_all(&dir).map_err(err)?;
    fs::write(dir.join("wsl.py"), include_str!("wsl.py")).map_err(err)?;
    let manifest = dir.join("manifest.json");
    fs::write(&manifest, serde_json::to_vec(&inputs).map_err(err)?).map_err(err)?;
    let mut cmd = Command::new(
        PathBuf::from(env::var_os("SystemRoot").ok_or("Missing Windows root")?)
            .join("System32/wsl.exe"),
    );
    cmd.current_dir(root)
        .args(["--exec", "python3", "-I"])
        .arg(format!(
            "target/reins/bridge-{}-{gate}/wsl.py",
            std::process::id()
        ))
        .arg(gate)
        .arg(crate::VERSION);
    if inputs.is_none() {
        cmd.arg("probe");
    }
    let mut output = cmd
        .stdin(fs::File::open(manifest).map_err(err)?)
        .output()
        .map_err(err)?;
    // WSL launcher errors can be UTF-16LE on Windows, unlike Linux stdout.
    if !output.status.success() && output.stdout.contains(&0) {
        let wide = output
            .stdout
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect::<Vec<_>>();
        output.stdout = String::from_utf16_lossy(&wide).into_bytes();
    }
    Ok(output)
}
fn probe(cmd: &mut Command) -> String {
    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unavailable".into())
}
fn tools(root: &Path, gates: &[&str]) -> Result<Value, String> {
    let mut v = json!({
        "rustc":probe(Command::new("rustc").arg("-vV")),
        "cargo":probe(cargo_command(root).arg("--version")),
        "fmt":probe(cargo_command(root).args(["fmt","--version"])),
        "clippy":probe(cargo_command(root).args(["clippy","--version"])),
    });
    for gate in gates {
        let name = *gate;
        if linux(name) {
            let out = wsl(root, name, None).map_err(|e| format!("incomplete WSL {name}: {e}"))?;
            *v.slot(name)? = json!(format!(
                "WSL: {}",
                if out.status.success() {
                    String::from_utf8_lossy(&out.stdout).trim().to_string()
                } else {
                    format!(
                        "{} {}\nWSL tool unavailable",
                        String::from_utf8_lossy(&out.stdout).trim(),
                        String::from_utf8_lossy(&out.stderr).trim()
                    )
                }
            ));
        } else if name == "verus" {
            if let Some(path) = verify_l3::find_cargo_verus_binary(root) {
                *v.slot("cargo_verus_sha256")? = json!(hash(&path)?);
                let verus = path.with_file_name(if cfg!(windows) { "verus.exe" } else { "verus" });
                if verus.is_file() {
                    *v.slot("verus_sha256")? = json!(hash(&verus)?);
                    for name in [
                        "z3",
                        "rust_verify",
                        "libvstd.rlib",
                        "vstd.vir",
                        "version.json",
                    ] {
                        let mut sibling = path.with_file_name(name);
                        if cfg!(windows) && sibling.extension().is_none() {
                            sibling.set_extension("exe");
                        }
                        if sibling.is_file() {
                            *v.slot(&format!("{name}_sha256"))? = json!(hash(&sibling)?);
                        }
                    }
                }
            }
            *v.slot(name)? = json!(
                verify_l3::find_cargo_verus_binary(root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "unavailable".into())
            );
        } else if matches!(name, "coverage" | "mutants" | "kani") {
            let tool = if name == "coverage" { "llvm-cov" } else { name };
            *v.slot(name)? = json!(probe(cargo_command(root).args([tool, "--version"])));
            if name == "mutants" && cfg!(target_os = "linux") {
                *v.slot("prlimit")? = json!(probe(
                    Command::new(crate::mutation::PRLIMIT).arg("--version")
                ));
            }
        }
    }
    Ok(v)
}

fn child(
    ws: &WorkspaceInfo,
    gate: &str,
    files: &Inputs,
    opts: &Options,
    run_dir: &Path,
) -> Result<Output, String> {
    if linux(gate) {
        return wsl(&ws.root, gate, Some(files));
    }
    let mut cmd = Command::new(env::current_exe().map_err(err)?);
    cmd.current_dir(&ws.root).arg(gate);
    if gate == "check" {
        if let Some(base) = &opts.base_ref {
            cmd.args(["--base", base]);
        }
        if opts.ci_mode {
            cmd.arg("--ci");
        }
        if opts.run_miri {
            cmd.arg("--miri");
        }
    }
    if gate == "coverage" {
        cmd.env("CARGO_LLVM_COV_TARGET_DIR", run_dir.join("cov"));
    }
    cmd.output().map_err(err)
}

pub(crate) fn proof_count(gate: &str, log: &str) -> Option<usize> {
    match gate {
        "kani" => log
            .lines()
            .filter_map(|s| {
                s.split_once("Complete - ")?
                    .1
                    .split_once(" successfully verified harnesses")?
                    .0
                    .trim()
                    .parse::<usize>()
                    .ok()
            })
            .try_fold(0usize, usize::checked_add),
        "verus" => log.lines().rev().find_map(|s| {
            s.split_once("verification results:: ")?
                .1
                .split_once(" verified, 0 errors")?
                .0
                .trim()
                .parse()
                .ok()
        }),
        _ => None,
    }
}

fn check_baseline(root: &Path, external: &Path) -> Result<(), String> {
    if external
        .canonicalize()
        .map_err(err)?
        .starts_with(root.canonicalize().map_err(err)?)
        || hash(external)? != hash(&root.join("reins.lock"))?
    {
        return Err("External baseline inside project or mismatched. Review reins.lock.".into());
    }
    Ok(())
}

// Store a digest only. Build options can contain private paths or credentials.
fn build_environment() -> Result<String, String> {
    let mut options = Inputs::new();
    for (key, value) in env::vars_os() {
        let name = key.to_string_lossy();
        if matches!(
            name.as_ref(),
            "RUSTFLAGS"
                | "CARGO_ENCODED_RUSTFLAGS"
                | "RUSTUP_TOOLCHAIN"
                | "RUSTC"
                | "RUSTC_WRAPPER"
                | "RUSTC_WORKSPACE_WRAPPER"
                | "CARGO_BUILD_TARGET"
                | "RUSTUP_HOME"
                | "KANI_FLAGS"
                | "VERUS_EXTRA_ARGS"
                | "CARGO_HOME"
        ) || name.starts_with("CARGO_PROFILE_")
            || name.starts_with("CARGO_FEATURE_")
            || name.starts_with("CARGO_CFG_")
            || name.starts_with("CARGO_BUILD_")
            || name.starts_with("CARGO_TARGET_") && name.ends_with("_RUSTFLAGS")
        {
            options.insert(name.into_owned(), value.to_string_lossy().into_owned());
        }
    }
    fingerprint(&options)
}

// Preserve verified package evidence even if a later gate prevents delivery.
fn record_pending(spec: &crate::specification::Spec, data: &mut Value) -> Result<(), String> {
    let mut rows = crate::specification::rows(spec, data);
    for row in &mut rows {
        let pending = row.slot("gaps")?.take();
        *row.slot("gaps")? = json!([]);
        *row.slot("pending")? = pending;
    }
    *data.slot("requirements")? = json!(rows);
    Ok(())
}

fn platform(gate: &str) -> &'static str {
    if linux(gate) {
        "WSL/Linux"
    } else {
        env::consts::OS
    }
}

fn mutation_status(exit: Option<i32>, log: &str) -> &'static str {
    match exit {
        Some(0) => "passed",
        Some(1) if log.contains("L1 mutation testing gate FAILED") => "failed",
        _ => "incomplete",
    }
}

fn gate_run(
    ws: &WorkspaceInfo,
    opts: &Options,
    dir: &Path,
    files: &Inputs,
    report: &mut Value,
    spec: Option<&crate::specification::Spec>,
) -> Result<(), String> {
    if opts.allow_spec_edit || opts.in_diff.is_some() {
        return Err("Formal verification forbids scope or baseline overrides".into());
    }
    if let Some(base) = &opts.baseline {
        check_baseline(&ws.root, base)?;
        *report.slot("baseline_path")? = json!(std::path::absolute(base).map_err(err)?);
    }
    if let Some(tools) = report.field("tools").as_object() {
        let missing = tools
            .iter()
            .filter(|(_, v)| v.as_str().is_some_and(|s| s.ends_with("unavailable")))
            .map(|(name, detail)| format!("{name} ({})", detail.as_str().unwrap_or("unavailable")))
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(format!(
                "incomplete Missing tools {}. Run cargo reins doctor to check paths and WSL.",
                missing.join(", ")
            ));
        }
    }
    let cached = proof_cache::load(&ws.root, opts, report)?;
    let gates = report
        .field("plan")
        .as_array()
        .ok_or("missing plan")?
        .clone();
    for item in gates {
        let gate = item.as_str().ok_or("invalid gate")?;
        eprintln!(
            "→ {gate} [{}]",
            if linux(gate) { "WSL" } else { env::consts::OS }
        );
        if let Some(old) = &cached
            && proof_cache::reuse(old, gate, dir, report)?
        {
            eprintln!("  reused trusted {gate} receipt");
            continue;
        }
        let out =
            child(ws, gate, files, opts, dir).map_err(|e| format!("incomplete {gate}: {e}"))?;
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let path = dir.join(format!("{gate}.log"));
        fs::write(&path, &log).map_err(err)?;
        let count = if gate == "verus" {
            log.lines()
                .filter_map(|line| {
                    line.split_once("OK (Verus package ")?
                        .1
                        .split_once(": ")?
                        .1
                        .split_once(" verified")?
                        .0
                        .parse::<usize>()
                        .ok()
                })
                .try_fold(0usize, usize::checked_add)
        } else {
            proof_count(gate, &log)
        };
        let missing = count == Some(0) || matches!(gate, "kani" | "verus") && count.is_none();
        let mut status = if out.status.success() && !missing {
            "passed"
        } else {
            "failed"
        };
        if (out.status.success() && missing)
            || out.status.code().is_none()
            || out.status.code() == Some(2) && !linux(gate)
            || !out.status.success()
                && (report
                    .field("tools")
                    .field(gate)
                    .as_str()
                    .is_some_and(|s| s.ends_with("unavailable"))
                    || [
                        "incomplete: missing",
                        "incomplete WSL",
                        "not installed",
                        "not found on",
                        "No such file",
                        "profiler_builtins",
                        "could not be invoked",
                        "timed out",
                    ]
                    .iter()
                    .any(|word| log.contains(word)))
        {
            status = "incomplete";
        }
        if gate == "mutants" {
            status = mutation_status(out.status.code(), &log);
        }
        let details: Vec<_> = log
            .lines()
            .filter(|s| {
                s.contains(" OK (")
                    || s.contains(" SKIP (")
                    || s.contains("Summary (")
                    || s.contains("Mutation limits:")
                    || s.contains("successfully verified")
                    || s.contains("verification results::")
            })
            .collect();
        report
            .slot("steps")?
            .as_array_mut()
            .ok_or("missing steps")?
            .push(json!({
                "name": gate, "platform": platform(gate), "status": status,
                "exit": out.status.code(), "proof_count": count, "log": path, "summary": details,
                "log_sha256":hash(&path)?
            }));
        if status != "passed" {
            if gate == "mutants" {
                let diagnosis = if status == "failed" {
                    "score_below_policy"
                } else if log.contains("Mutation score inconclusive") {
                    "allocation_failure"
                } else {
                    "interrupted"
                };
                *report.slot("mutation_issue")? = json!(diagnosis);
                return Err(format!(
                    "{status} mutants ({diagnosis}, {}). {}",
                    out.status,
                    path.display()
                ));
            }
            return Err(format!(
                "{status} {gate}: {}\n{}",
                path.display(),
                log.lines()
                    .rev()
                    .take(12)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        if inputs(&ws.root)? != *files {
            return Err(format!("incomplete Inputs changed during {gate}"));
        }
    }
    *report.slot("delivery_status")? = json!("started");
    deliver(ws, dir, report, spec)?;
    *report.slot("delivery_status")? = json!("completed");
    if let Some(base) = &opts.baseline {
        check_baseline(&ws.root, base).map_err(|e| format!("incomplete {e}"))?;
    }
    if inputs(&ws.root)? != *files {
        return Err("incomplete Inputs changed during delivery".into());
    }
    Ok(())
}

fn deliver(
    ws: &WorkspaceInfo,
    dir: &Path,
    report: &mut Value,
    spec: Option<&crate::specification::Spec>,
) -> Result<(), String> {
    let out = cargo_command(&ws.root)
        .args([
            "build",
            "--release",
            "--locked",
            "--message-format=json-render-diagnostics",
        ])
        .args(scope::package_args(ws, false)?)
        .output()
        .map_err(err)?;
    fs::write(dir.join("build.log"), &out.stderr).map_err(err)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let mut binaries = BTreeMap::new();
    let mut libs = BTreeMap::new();
    for line in out.stdout.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let v: Value = serde_json::from_slice(line).map_err(err)?;
        if let Some(paths) = v.field("filenames").as_array()
            && let Some(src) = v.field("manifest_path").as_str()
            && let Some(member) = ws
                .members
                .iter()
                .find(|m| m.manifest_path == Path::new(src))
        {
            for path in paths.iter().filter_map(Value::as_str).map(Path::new) {
                if path
                    .extension()
                    .is_some_and(|e| e == "rlib" || e == "dll" || e == "so" || e == "dylib")
                {
                    libs.insert(
                        format!(
                            "{}:{}",
                            member.name,
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        path.to_owned(),
                    );
                }
            }
        }
        if let (Some(path), Some(name)) = (
            v.field("executable").as_str(),
            v.field("target").field("name").as_str(),
        ) && binaries
            .insert(name.to_owned(), PathBuf::from(path))
            .is_some()
        {
            return Err(format!("Ambiguous binary: {name}"));
        }
    }
    if binaries.is_empty() && libs.is_empty() {
        return Err("incomplete No binary or library to deliver".into());
    }
    for (name, path) in binaries.iter().chain(libs.iter()) {
        let output = dir.join(path.file_name().ok_or("invalid artifact name")?);
        fs::copy(path, &output).map_err(err)?;
        *report.slot("artifacts")?.slot(name)? = json!({"path":output,"sha256":hash(&output)?});
    }
    if let Some(spec) = spec {
        let mut evidence = Vec::new();
        let outcome = crate::evidence::cases(spec, dir, report.field("artifacts"), &mut evidence);
        *report.slot("cases")? = json!(evidence);
        let rows = crate::specification::rows(spec, report);
        *report.slot("requirements")? = json!(rows);
        outcome?;
        if rows
            .iter()
            .any(|row| row.field("gaps").as_array().is_none_or(|g| !g.is_empty()))
        {
            return Err("incomplete: missing evidence for a declared requirement".into());
        }
    }
    validate_artifacts(report)
}
fn validate_artifacts(report: &Value) -> Result<(), String> {
    for (name, details) in report
        .field("artifacts")
        .as_object()
        .ok_or("invalid artifact list")?
    {
        let path = Path::new(details.field("path").as_str().ok_or("invalid artifact")?);
        if !path.is_file() || *details.field("sha256") != hash(path)? {
            return Err(format!("Missing or changed artifact: {name}"));
        }
    }
    Ok(())
}
fn display(v: &Value, opts: &Options) {
    if opts.json {
        crate::specification::print_json(v, opts);
        return;
    }
    let text = |key: &str| v.field(key).as_str().unwrap_or("—");
    let label = |status: &str| match status {
        "passed" => opts.tr("passed", "通过"),
        "failed" => opts.tr("failed", "不通过"),
        "diagnostic" => opts.tr("environment only", "环境诊断，不代表验收"),
        _ => opts.tr("incomplete", "未完成"),
    };
    println!("Reins · {} · {}", label(text("status")), text("host"));
    println!(
        "{} {}   {} {}",
        opts.tr("Scope", "范围"),
        v.field("packages"),
        opts.tr("Excluded", "范围外"),
        v.field("excluded")
    );
    println!("{} {}", opts.tr("Plan", "计划"), v.field("plan"));
    if opts.command == "doctor" {
        println!(
            "{} {}",
            opts.tr("Tool selection", "工具选择依据"),
            v.field("selection")
        );
        println!(
            "{} {}",
            opts.tr("Execution", "执行环境"),
            v.field("execution")
        );
        if let Some(tools) = v.field("tools").as_object() {
            for (name, tool) in tools {
                println!("  {name:<12} {}", tool.as_str().unwrap_or("—"));
            }
        }
        return;
    }
    if let Some(steps) = v.field("steps").as_array() {
        for step in steps {
            let name = step.field("name").as_str().unwrap_or("?");
            println!(
                "  {name:<14} {}  {}",
                label(step.field("status").as_str().unwrap_or("?")),
                step.field("platform").as_str().unwrap_or("?")
            );
            if let Some(source) = step.field("reused_from").as_str() {
                println!(
                    "    {} {source}",
                    opts.tr("Reused proof from", "复用已核准的证明")
                );
            }
            if let Some(items) = step.field("summary").as_array() {
                for item in items.iter().filter_map(Value::as_str).filter(|line| {
                    line.contains("package ")
                        || line.contains("lines ")
                        || line.contains("Mutation limits:")
                        || line.contains("Summary (")
                }) {
                    let line = item.trim();
                    if opts.zh && line.starts_with("Mutation limits:") {
                        println!(
                            "    {}",
                            line.replace("Mutation limits: jobs=", "变异测试并发数 ")
                                .replace(
                                    ", address_space_mib=",
                                    "，每个 Linux 测试进程的地址空间上限 "
                                )
                                .replace(" per Linux test process", " MiB")
                        );
                    } else if opts.zh && line.starts_with("Summary (") {
                        println!(
                            "    {}",
                            line.replace("Summary (", "变异汇总 (")
                                .replace("caught=", "捕获=")
                                .replace("missed=", "漏检=")
                                .replace("timeout=", "超时=")
                                .replace("allocation_failures=", "分配失败=")
                                .replace("unviable=", "无法编译=")
                                .replace("score ", "得分 ")
                                .replace("(min ", "(最低 ")
                        );
                    } else {
                        println!("    {line}");
                    }
                }
            }
        }
    }
    if v.field("delivery_status") == "not_run" {
        println!(
            "{}",
            opts.tr(
                "Release cases pending. Earlier checks are listed above.",
                "交付样例尚未执行，已完成的检查见上方。"
            )
        );
    } else {
        crate::specification::display(v, opts);
    }
    if text("status") == "passed" {
        if let Some(artifacts) = v.field("artifacts").as_object() {
            for (name, artifact) in artifacts {
                println!(
                    "{} {name}  {}",
                    opts.tr("Artifact", "交付"),
                    artifact.field("path").as_str().unwrap_or("?")
                );
            }
        }
        if let Some(cases) = v.field("cases").as_array() {
            for case in cases {
                println!(
                    "{} {}",
                    opts.tr("Checked", "已核对"),
                    case.field("requirement")
                        .as_str()
                        .or_else(|| case.field("function").as_str())
                        .unwrap_or("?")
                );
            }
        }
    }
    println!(
        "{} {} · {} {} · {}",
        opts.tr("Evidence", "证据"),
        text("directory"),
        opts.tr("Baseline", "基线"),
        text("baseline"),
        opts.tr("Local permissions not isolated", "未隔离本机权限")
    );
    if opts.zh {
        println!(
            "不覆盖外部依赖内部行为。Kani 仅证明各验证入口的输入域。Verus 依赖规格和可信原语，宏体未做常规变异测试。"
        );
    } else if let Some(notes) = v.field("scope_notes").as_array() {
        for note in notes.iter().filter_map(Value::as_str) {
            println!("  {note}");
        }
    }
}

fn failure(v: &Value, opts: &Options) -> String {
    let incomplete = v.field("status") == "incomplete";
    let prefix = if incomplete { "incomplete" } else { "failed" };
    if let Some(issue) = v.field("mutation_issue").as_str()
        && let Some(step) = v.field("steps").as_array().and_then(|a| a.last())
    {
        let msg = match issue {
            "score_below_policy" => opts.tr(
                "Mutation score below policy or no testable mutants.",
                "变异得分未达标或没有可测试的变异。",
            ),
            "allocation_failure" => opts.tr(
                "Allocation failures prevented a conclusive score. Check memory and the test log.",
                "内存分配失败影响了评分，请检查可用内存和测试日志。",
            ),
            _ => opts.tr(
                "Mutation run interrupted. Check available memory, the baseline tests and runner logs.",
                "变异测试中断，请检查可用内存、原版测试和运行日志。",
            ),
        };
        return format!(
            "{prefix} {msg} ({} {})\n{}",
            opts.tr("exit", "退出码"),
            step.field("exit"),
            step.field("log").as_str().unwrap_or("—")
        );
    }
    let reason = v
        .field("reason")
        .as_str()
        .unwrap_or("No current verification");
    if incomplete && !reason.starts_with("incomplete") {
        format!("incomplete {reason}")
    } else {
        reason.to_owned()
    }
}

pub(crate) fn run(ws: &WorkspaceInfo, excluded: &[String], opts: &Options) -> Result<(), String> {
    let base = if let Some(folder) = env::var_os("REINS_RECEIPTS") {
        let external = PathBuf::from(folder).canonicalize().map_err(err)?;
        if external.starts_with(ws.root.canonicalize().map_err(err)?) {
            return Err("REINS_RECEIPTS must be outside the workspace".into());
        }
        external.join(format!(
            "{:x}",
            Sha256::digest(ws.root.to_string_lossy().as_bytes())
        ))
    } else {
        ws.root.join("target/reins")
    };
    let latest = base.join("latest.json");
    let success = base.join("success.json");
    if opts.command == "report" {
        let mut data: Value = serde_json::from_slice(
            &fs::read(latest).map_err(|e| format!("incomplete No local receipt: {e}"))?,
        )
        .map_err(err)?;
        if data.field("schema") == 1 {
            let label = match data.field("status").as_str() {
                Some("通过") => "passed",
                Some("不通过") => "failed",
                _ => "incomplete",
            };
            *data.slot("status")? = json!(label);
        }
        *data.slot("last_success")? = if success.exists() {
            serde_json::from_slice::<Value>(&fs::read(success).map_err(err)?)
                .map_err(err)?
                .field("directory")
                .clone()
        } else {
            Value::Null
        };
        if !opts.json {
            println!(
                "{} {}",
                opts.tr("Previous success", "上一次通过"),
                data.field("last_success")
            );
        }
        let state = validate_artifacts(&data).and_then(|()| {
            if *data.field("tool_sha256") != hash(&env::current_exe().map_err(err)?)? {
                return Err("Tool changed. Verify again.".into());
            }
            if let Some(path) = data.field("baseline_path").as_str() {
                check_baseline(&ws.root, Path::new(path))?;
            }
            if let Some(path) = &opts.baseline {
                check_baseline(&ws.root, path)?;
            }
            if data.field("status") == "passed" {
                let gates = data
                    .field("plan")
                    .as_array()
                    .ok_or("Missing plan")?
                    .iter()
                    .map(|v| v.as_str().ok_or("Invalid plan"))
                    .collect::<Result<Vec<_>, _>>()?;
                if *data.field("build_env_sha256") != build_environment()?
                    || *data.field("tools") != tools(&ws.root, &gates)?
                {
                    return Err("Build settings or tool versions changed. Verify again.".into());
                }
            }
            if *data.field("input") != fingerprint(&inputs(&ws.root)?)? {
                return Err("Inputs changed. Verify again.".into());
            }
            Ok(())
        });
        if let Err(e) = state {
            *data.slot("status")? = json!("incomplete");
            *data.slot("reason")? = json!(e);
            *data.slot("mutation_issue")? = Value::Null;
        }
        display(&data, opts);
        return match data.field("status").as_str() {
            Some("passed") => Ok(()),
            _ => Err(failure(&data, opts)),
        };
    }
    let cfg = ReinsConfig::load(ws)?;
    let gates = plan(ws, &cfg, opts);
    let packages = ws
        .members
        .iter()
        .map(|m| (&m.name, cfg.level_for(&m.name).to_string()))
        .collect::<BTreeMap<_, _>>();
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_nanos()
        .to_string();
    let dir = base.join(id);
    let mut data = json!({
        "schema": 2, "version": crate::VERSION, "host": format!("{}-{}",env::consts::ARCH,env::consts::OS),
        "packages": packages, "excluded": excluded, "plan": gates,
        "execution":gates.iter().map(|g|(*g,platform(g))).collect::<BTreeMap<_,_>>(),
        "tools": tools(&ws.root,&gates)?, "steps": [], "status": "incomplete",
        "artifacts": {}, "cases": [], "baseline":opts.baseline.as_ref().map_or("project",|_|"external lock"),
        "isolated":false, "profile":"release", "features":"Cargo defaults",
        "build_env_sha256":build_environment()?,
        "tool_sha256":hash(&env::current_exe().map_err(err)?)?,
        "workspace":ws.root,
        "selection":gates.iter().map(|g|(*g,match *g {
            "kani"=>"L2 / also_require_kani / explicit",
            "verus"=>"L3 / explicit",
            "coverage"=>"L1+ / explicit",
            "mutants"=>"L1 or L2 / explicit",
            _=>"all levels"
        })).collect::<BTreeMap<_,_>>(),
        "proof_cache":"fresh run",
        "scope_notes": ["External dependency behavior is outside scope.", "Kani covers only the domain of each harness.",
                        "Verus assumes the specs and trusted primitives. Ordinary mutations exclude macro bodies."]
    });
    if opts.command == "doctor" {
        *data.slot("status")? = json!("diagnostic");
        display(&data, opts);
        if data.field("tools").as_object().is_some_and(|t| {
            t.values()
                .any(|v| v.as_str().is_some_and(|s| s.ends_with("unavailable")))
        }) {
            return Err(
                opts.tr(
                    "incomplete Required tools unavailable. Check the tool paths or WSL installation.",
                    "incomplete 所需工具不可用，请检查工具路径或 WSL 安装情况。",
                ).into(),
            );
        }
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(err)?;
    *data.slot("directory")? = json!(dir);
    fs::write(&latest, data.to_string()).map_err(err)?;
    let result = inputs(&ws.root).and_then(|files| {
        *data.slot("input")? = json!(fingerprint(&files)?);
        if gates.iter().any(|g| matches!(*g, "kani" | "verus")) {
            *data.slot("resolution")? = json!(proof_cache::resolution(&ws.root, &files));
        }
        fs::write(
            dir.join("inputs.json"),
            serde_json::to_vec_pretty(&files).map_err(err)?,
        )
        .map_err(err)?;
        let spec = crate::specification::prepare(ws, &cfg, &mut data)?;
        *data.slot("delivery_status")? = json!("not_run");
        let run = gate_run(ws, opts, &dir, &files, &mut data, spec.as_ref());
        if let Some(spec) = &spec
            && data.field("delivery_status") == "not_run"
        {
            record_pending(spec, &mut data)?;
        }
        run
    });
    match &result {
        Ok(()) => *data.slot("status")? = json!("passed"),
        Err(e) => {
            *data.slot("status")? = json!(if e.starts_with("incomplete") {
                "incomplete"
            } else {
                "failed"
            });
            *data.slot("reason")? = json!(e);
        }
    }
    let content = serde_json::to_vec_pretty(&data).map_err(err)?;
    fs::write(dir.join("report.json"), &content).map_err(err)?;
    fs::write(latest, &content).map_err(err)?;
    if result.is_ok() {
        fs::write(success, content).map_err(err)?;
    }
    display(&data, opts);
    result.map_err(|_| failure(&data, opts))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_mutations_do_not_imply_a_low_score() {
        let noise = "MISSED example\nTIMEOUT example\nINFO Auto-set test timeout to 20s";
        assert_eq!(mutation_status(Some(15), noise), "incomplete");
        assert_eq!(mutation_status(None, noise), "incomplete");
        assert_eq!(mutation_status(Some(2), noise), "incomplete");
        assert_eq!(mutation_status(Some(0), noise), "passed");
        assert_eq!(
            mutation_status(Some(1), "L1 mutation testing gate FAILED"),
            "failed"
        );
    }

    #[test]
    fn prior_proofs_stay_visible_while_release_cases_wait() {
        let spec: crate::specification::Spec = toml::from_str(
            r#"
            [[requirement]]
            id="plate"
            title="Plate export"
            inputs="Mesh"
            errors="None"
            tolerance="Exact"
            resources="No claim"
            performance="No claim"
            cases=["export"]
            proof="mesh::exec::index"
            "#,
        )
        .expect("fixture");
        let mut report = json!({"steps":[{"name":"verus","status":"passed","summary":[" OK (Verus package mesh: 157 verified)"]},{"name":"mutants","status":"incomplete"}]});
        record_pending(&spec, &mut report).expect("pending");
        let row = &report["requirements"][0];
        assert_eq!(row["pending"], json!(["export"]));
        assert_eq!(row["evidence"][0]["kind"], "deductive");
        assert_eq!(row["gaps"], json!([]));
    }

    #[test]
    fn static_inventory_does_not_count_as_proof() {
        assert_eq!(proof_count("kani", "21 Kani harness(es)"), Some(0));
        assert_eq!(
            proof_count(
                "kani",
                "Complete - 21 successfully verified harnesses, 0 failures"
            ),
            Some(21)
        );
        assert_eq!(
            proof_count(
                "verus",
                "verification results:: 2408 verified, 0 errors\nverification results:: 0 verified, 0 errors"
            ),
            Some(0)
        );
    }
}
