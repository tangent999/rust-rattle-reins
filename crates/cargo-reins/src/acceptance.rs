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

trait Fields {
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
        .arg(gate);
    if inputs.is_none() {
        cmd.arg("probe");
    }
    let stdout = dir.join("out");
    let stderr = dir.join("err");
    let status = cmd
        .stdin(fs::File::open(manifest).map_err(err)?)
        .stdout(fs::File::create(&stdout).map_err(err)?)
        .stderr(fs::File::create(&stderr).map_err(err)?)
        .status()
        .map_err(err)?;
    Ok(Output {
        status,
        stdout: fs::read(stdout).map_err(err)?,
        stderr: fs::read(stderr).map_err(err)?,
    })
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
            let out = wsl(root, name, None).map_err(|e| format!("未完成 WSL {name}: {e}"))?;
            *v.slot(name)? = json!(format!(
                "WSL: {}",
                if out.status.success() {
                    String::from_utf8_lossy(&out.stdout).trim().to_string()
                } else {
                    "unavailable".into()
                }
            ));
        } else if name == "verus" {
            if let Some(path) = verify_l3::find_cargo_verus_binary(root) {
                *v.slot("cargo_verus_sha256")? = json!(hash(&path)?);
                let verus = path.with_file_name(if cfg!(windows) { "verus.exe" } else { "verus" });
                if verus.is_file() {
                    *v.slot("verus_sha256")? = json!(hash(&verus)?);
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
        return Err("独立基线位于仓库内或内容不匹配，请人工审查 reins.lock 的变更".into());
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
        ) || name.starts_with("CARGO_PROFILE_")
            || name.starts_with("CARGO_TARGET_") && name.ends_with("_RUSTFLAGS")
        {
            options.insert(name.into_owned(), value.to_string_lossy().into_owned());
        }
    }
    fingerprint(&options)
}

fn gate_run(
    ws: &WorkspaceInfo,
    opts: &Options,
    dir: &Path,
    files: &Inputs,
    report: &mut Value,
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
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(format!(
                "未完成 缺少必需工具 {}，运行 cargo reins doctor 检查工具路径和 WSL",
                missing.join(", ")
            ));
        }
    }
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
        let out = child(ws, gate, files, opts, dir).map_err(|e| format!("未完成 {gate}: {e}"))?;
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
            "通过"
        } else {
            "不通过"
        };
        if (out.status.success() && missing)
            || out.status.code().is_none()
            || !out.status.success()
                && (report
                    .field("tools")
                    .field(gate)
                    .as_str()
                    .is_some_and(|s| s.ends_with("unavailable"))
                    || [
                        "未完成",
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
            status = "未完成";
        }
        let details: Vec<_> = log
            .lines()
            .filter(|s| {
                s.contains(" OK (")
                    || s.contains(" SKIP (")
                    || s.contains("Summary (")
                    || s.contains("successfully verified")
                    || s.contains("verification results::")
            })
            .collect();
        report.slot("steps")?.as_array_mut().ok_or("missing steps")?.push(json!({"name":gate,"platform":if linux(gate){"WSL/Linux"}else{env::consts::OS},"status":status,"exit":out.status.code(),"proof_count":count,"log":path,"summary":details}));
        if status != "通过" {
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
            return Err(format!("未完成 输入在 {gate} 期间变更"));
        }
    }
    deliver(ws, dir, report)?;
    if let Some(base) = &opts.baseline {
        check_baseline(&ws.root, base).map_err(|e| format!("未完成 {e}"))?;
    }
    if inputs(&ws.root)? != *files {
        return Err("未完成 交付期间源码发生变化".into());
    }
    Ok(())
}

fn deliver(ws: &WorkspaceInfo, dir: &Path, report: &mut Value) -> Result<(), String> {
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
        return Err("未完成 没有找到可交付的二进制或库".into());
    }
    for (name, path) in binaries.iter().chain(libs.iter()) {
        let output = dir.join(path.file_name().ok_or("invalid artifact name")?);
        fs::copy(path, &output).map_err(err)?;
        *report.slot("artifacts")?.slot(name)? = json!({"path":output,"sha256":hash(&output)?});
    }
    *report.slot("cases")? = crate::evidence::cases(&ws.root, dir, report.field("artifacts"))?;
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
            return Err(format!("产物已改变或缺失: {name}"));
        }
    }
    Ok(())
}
fn display(v: &Value, opts: &Options) {
    if opts.json {
        println!("{v}");
        return;
    }
    let text = |key: &str| v.field(key).as_str().unwrap_or("—");
    println!("Reins · {} · {}", text("status"), text("host"));
    println!(
        "范围 {}   范围外 {}",
        v.field("packages"),
        v.field("excluded")
    );
    println!("计划 {}", v.field("plan"));
    if opts.command == "doctor" {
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
                step.field("status").as_str().unwrap_or("?"),
                step.field("platform").as_str().unwrap_or("?")
            );
            if let Some(items) = step.field("summary").as_array() {
                for item in items.iter().filter_map(Value::as_str).filter(|line| {
                    line.contains("package ")
                        || line.contains("lines ")
                        || line.contains("Summary (")
                }) {
                    println!("    {}", item.trim());
                }
            }
        }
    }
    if let Some(reason) = v.field("reason").as_str() {
        println!("{reason}");
    }
    if text("status") == "通过" {
        if let Some(artifacts) = v.field("artifacts").as_object() {
            for (name, artifact) in artifacts {
                println!(
                    "交付 {name}  {}",
                    artifact.field("path").as_str().unwrap_or("?")
                );
            }
        }
        if let Some(cases) = v.field("cases").as_array() {
            for case in cases {
                println!(
                    "已核对 {}",
                    case.field("requirement")
                        .as_str()
                        .or_else(|| case.field("function").as_str())
                        .unwrap_or("?")
                );
            }
        }
    }
    println!(
        "证据 {} · 基线 {} · 未隔离本机权限",
        text("directory"),
        text("baseline")
    );
    if let Some(notes) = v.field("scope_notes").as_array() {
        for note in notes.iter().filter_map(Value::as_str) {
            println!("  {note}");
        }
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
            &fs::read(latest).map_err(|e| format!("未完成 无本地验收报告: {e}"))?,
        )
        .map_err(err)?;
        *data.slot("last_success")? = if success.exists() {
            serde_json::from_slice::<Value>(&fs::read(success).map_err(err)?)
                .map_err(err)?
                .field("directory")
                .clone()
        } else {
            Value::Null
        };
        if !opts.json {
            println!("上一次通过 {}", data.field("last_success"));
        }
        let state = validate_artifacts(&data).and_then(|()| {
            if *data.field("tool_sha256") != hash(&env::current_exe().map_err(err)?)? {
                return Err("验收工具已变化，请重验".into());
            }
            if let Some(path) = data.field("baseline_path").as_str() {
                check_baseline(&ws.root, Path::new(path))?;
            }
            if let Some(path) = &opts.baseline {
                check_baseline(&ws.root, path)?;
            }
            if data.field("status") == "通过" {
                let gates = data
                    .field("plan")
                    .as_array()
                    .ok_or("验收计划缺失")?
                    .iter()
                    .map(|v| v.as_str().ok_or("验收计划无效"))
                    .collect::<Result<Vec<_>, _>>()?;
                if *data.field("build_env_sha256") != build_environment()?
                    || *data.field("tools") != tools(&ws.root, &gates)?
                {
                    return Err("构建参数或工具版本已变化，请重验".into());
                }
            }
            if *data.field("input") != fingerprint(&inputs(&ws.root)?)? {
                return Err("输入已变化，请重验".into());
            }
            Ok(())
        });
        if let Err(e) = state {
            *data.slot("status")? = json!("未完成");
            *data.slot("reason")? = json!(e);
        }
        display(&data, opts);
        return match data.field("status").as_str() {
            Some("通过") => Ok(()),
            Some("不通过") => Err("最近验收不通过".into()),
            _ => Err("未完成，请重新验收".into()),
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
        "schema": 1, "version": crate::VERSION, "host": format!("{}-{}",env::consts::ARCH,env::consts::OS),
        "packages": packages, "excluded": excluded, "plan": gates,
        "tools": tools(&ws.root,&gates)?, "steps": [], "status": "未完成",
        "artifacts": {}, "cases": [], "baseline":opts.baseline.as_ref().map_or("project",|_|"external lock"),
        "isolated":false, "profile":"release", "features":"Cargo defaults",
        "build_env_sha256":build_environment()?,
        "tool_sha256":hash(&env::current_exe().map_err(err)?)?,
        "proof_cache":"disabled; fresh run",
        "scope_notes": ["不覆盖外部依赖内部行为", "Kani 只证明各个 harness 定义的输入域",
                        "Verus 结论以规格和可信原语为前提，宏体不参与常规变异测试"]
    });
    if opts.command == "doctor" {
        *data.slot("status")? = json!("环境诊断，不代表验收");
        display(&data, opts);
        if data.field("tools").as_object().is_some_and(|t| {
            t.values()
                .any(|v| v.as_str().is_some_and(|s| s.ends_with("unavailable")))
        }) {
            return Err("未完成 工具缺失，请检查工具路径或 WSL 安装".into());
        }
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(err)?;
    *data.slot("directory")? = json!(dir);
    fs::write(&latest, data.to_string()).map_err(err)?;
    let result = inputs(&ws.root).and_then(|files| {
        *data.slot("input")? = json!(fingerprint(&files)?);
        fs::write(
            dir.join("inputs.json"),
            serde_json::to_vec_pretty(&files).map_err(err)?,
        )
        .map_err(err)?;
        gate_run(ws, opts, &dir, &files, &mut data)
    });
    match &result {
        Ok(()) => *data.slot("status")? = json!("通过"),
        Err(e) => {
            *data.slot("status")? = json!(if e.starts_with("未完成") {
                "未完成"
            } else {
                "不通过"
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
    result
}

#[cfg(test)]
mod tests {
    use super::*;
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
