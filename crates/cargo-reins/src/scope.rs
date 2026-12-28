//! Resolve the approved scope once, before running any gate or inventory.
use crate::{Options, WorkspaceInfo, cargo_command, run_cargo_step};
use std::{collections::BTreeSet, fs};

pub(crate) fn header(packages: &[String]) -> Result<String, String> {
    if packages.is_empty() {
        return Ok(String::new());
    }
    let include = serde_json::to_string(packages).map_err(|e| e.to_string())?;
    Ok(format!(
        "scope = {{ mode = \"packages\", include = {include} }}\n\n"
    ))
}

fn filter(ws: &mut WorkspaceInfo, names: &[String]) -> Result<Vec<String>, String> {
    let mut requested = BTreeSet::new();
    for name in names {
        if !requested.insert(name) || !ws.members.iter().any(|m| m.name == *name) {
            return Err(format!("Unknown or duplicate package in scope: {name}"));
        }
    }
    if requested.is_empty() {
        return Err("Empty package scope".into());
    }
    let mut excluded = Vec::new();
    ws.members.retain(|m| {
        if requested.contains(&m.name) {
            true
        } else {
            excluded.push(m.name.clone());
            false
        }
    });
    Ok(excluded)
}

pub(crate) fn select(ws: &mut WorkspaceInfo) -> Result<Vec<String>, String> {
    let path = ws.root.join(".reins.toml");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc = raw.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let Some(value) = doc.get("scope") else {
        return Ok(Vec::new());
    };
    let scope = value.as_table().ok_or("scope must be a table")?;
    match scope.get("mode").and_then(toml::Value::as_str) {
        Some("workspace") if scope.len() == 1 => Ok(Vec::new()),
        Some("packages") if scope.len() == 2 && !doc.contains_key("scan_dirs") => {
            let names = scope
                .get("include")
                .and_then(toml::Value::as_array)
                .ok_or("scope.include must list packages")?
                .iter()
                .map(|v| v.as_str().map(str::to_owned).ok_or("Expected package name"))
                .collect::<Result<Vec<_>, _>>()?;
            filter(ws, &names)
        }
        _ => Err(
            "Invalid scope: use mode = workspace, or packages + include without scan_dirs".into(),
        ),
    }
}

pub(crate) fn init(ws: &mut WorkspaceInfo, opts: &Options) -> Result<(), String> {
    if let Some(module) = &opts.module {
        if !opts.dry_run || !opts.packages.is_empty() {
            return Err(
                "Use init --module PATH --dry-run to inspect, then select its owning package"
                    .into(),
            );
        }
        let target = fs::canonicalize(module).map_err(|e| e.to_string())?;
        let mut count = 0usize;
        for m in &ws.members {
            for dir in &m.src_dirs {
                if target
                    .starts_with(fs::canonicalize(ws.root.join(dir)).map_err(|e| e.to_string())?)
                {
                    println!(
                        "{} → {} (package boundary, not module-level verification)",
                        module.display(),
                        m.name
                    );
                    count = count.saturating_add(1);
                }
            }
        }
        if count == 0 {
            return Err("No owning package found under governed source roots".into());
        }
        return Ok(());
    }
    if !opts.packages.is_empty() {
        if ws.root.join(".reins.toml").exists() {
            return Err("Project already initialized. Review scope manually in .reins.toml before changing a baseline.".into());
        }
        println!("Outside scope: {:?}", filter(ws, &opts.packages)?);
    }
    for m in &ws.members {
        println!("Selected: {}", m.name);
    }
    crate::run_init(ws, opts)?;
    if ws.is_workspace {
        for m in &ws.members {
            let mut text = fs::read_to_string(&m.manifest_path).map_err(|e| e.to_string())?;
            if !text
                .parse::<toml::Table>()
                .map_err(|e| e.to_string())?
                .contains_key("lints")
            {
                println!("  Inherit workspace lints: {}", m.rel_manifest_path);
                if !opts.dry_run {
                    text.push_str("\n[lints]\nworkspace = true\n");
                    fs::write(&m.manifest_path, text).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn package_args(ws: &WorkspaceInfo, testable: bool) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    for m in &ws.members {
        if !testable || !m.is_untested_proc_macro {
            args.extend(["--package".to_owned(), m.name.clone()]);
        }
    }
    if args.is_empty() {
        return Err("No applicable packages selected".into());
    }
    Ok(args)
}

pub(crate) fn development(ws: &WorkspaceInfo, release: bool) -> Result<(), String> {
    let all = package_args(ws, false)?;
    let tested = package_args(ws, true)?;
    let run = |cmd: &str, pkgs: &[String], suffix: &[&str]| {
        let mut args = vec![cmd];
        args.extend(pkgs.iter().map(String::as_str));
        if release {
            args.push("--release");
        }
        args.extend_from_slice(suffix);
        run_cargo_step(&format!("cargo {}", args.join(" ")), &ws.root, &args)
    };
    if !release {
        run("fmt", &all, &["--", "--check"])?;
    }
    run("clippy", &all, &["--all-targets", "--", "-D", "warnings"])?;
    run(
        "test",
        &tested,
        &["--all-targets", "--", "--include-ignored"],
    )?;
    let meta = cargo_command(&ws.root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| e.to_string())?;
    if !meta.status.success() {
        return Err("Cannot enumerate doctest targets".into());
    }
    let doc: serde_json::Value = serde_json::from_slice(&meta.stdout).map_err(|e| e.to_string())?;
    let mut docs = Vec::new();
    for pkg in doc
        .get("packages")
        .ok_or("no packages")?
        .as_array()
        .ok_or("invalid metadata")?
    {
        if let Some(name) = pkg.get("name").ok_or("no name")?.as_str()
            && ws.members.iter().any(|m| m.name == name)
            && pkg
                .get("targets")
                .ok_or("no targets")?
                .as_array()
                .is_some_and(|ts| {
                    ts.iter().any(|t| {
                        t.get("doctest").and_then(serde_json::Value::as_bool) == Some(true)
                    })
                })
        {
            docs.extend(["--package".to_string(), name.to_string()]);
        }
    }
    if !docs.is_empty() {
        run("test", &docs, &["--doc"])?;
    }
    Ok(())
}

pub(crate) fn inspect(ws: &WorkspaceInfo, opts: &Options) -> Result<(), String> {
    let target = fs::canonicalize(opts.module.as_ref().ok_or("inspect --module PATH")?)
        .map_err(|e| e.to_string())?;
    let root = fs::canonicalize(&ws.root).map_err(|e| e.to_string())?;
    let mut owners = Vec::new();
    for m in &ws.members {
        for dir in &m.src_dirs {
            if target.starts_with(fs::canonicalize(root.join(dir)).map_err(|e| e.to_string())?) {
                owners.push(m.name.clone());
                break;
            }
        }
    }
    if owners.len() != 1 {
        return Err("Select exactly one package source subtree".into());
    }
    let mut files = Vec::new();
    if target.is_dir() {
        crate::audit::collect_rs_files(&target, &mut files)?;
    } else if target.extension().is_some_and(|ext| ext == "rs") {
        files.push(target);
    }
    if files.is_empty() {
        return Err("No Rust files selected".into());
    }
    let cfg = crate::ReinsConfig::load(ws)?;
    let mut problems = Vec::new();
    for path in files {
        let rel =
            crate::config::normalize_rel_path(&root, &path).ok_or("Path outside workspace")?;
        println!("AST: {rel}");
        let code = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        problems.extend(crate::audit::audit_rust_source_with_options(
            &rel,
            &code,
            cfg.is_spec_rs_file(&rel),
            cfg.l3.forbid_trusted_in_non_spec,
            cfg.is_in_l3_member(ws, &rel),
        )?);
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let package = owners.first().ok_or("No owner")?;
    run_cargo_step(
        &format!("Owner tests: {package}"),
        &ws.root,
        &[
            "test",
            "--package",
            package,
            "--all-targets",
            "--",
            "--include-ignored",
        ],
    )?;
    println!("仅对所选源码进行静态审计并运行所属包测试。未完成包级验收或数学证明。");
    Ok(())
}
