//! Manifest lint-inheritance enforcement (E4) and ancestor `.cargo/config`
//! rustflags guard (E5).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use toml::Value as TomlValue;

use crate::config::WorkspaceInfo;

/// Core Rust lints that MUST be configured as `forbid` in the root manifest.
pub(crate) const REQUIRED_FORBID_RUST_LINTS: &[&str] = &["unsafe_code", "unused_must_use"];

/// Core Clippy lints that MUST be configured as `forbid` in the root manifest.
pub(crate) const REQUIRED_FORBID_CLIPPY_LINTS: &[&str] = &[
    "unwrap_used",
    "expect_used",
    "panic",
    "panic_in_result_fn",
    "unwrap_in_result",
    "unreachable",
    "todo",
    "unimplemented",
    "dbg_macro",
    "exit",
    "get_unwrap",
    "disallowed_methods",
    "indexing_slicing",
    "string_slice",
    "arithmetic_side_effects",
    "cast_possible_truncation",
    "cast_sign_loss",
    "cast_possible_wrap",
    "cast_lossless",
    "fn_to_numeric_cast",
    "char_lit_as_u8",
    "ptr_as_ptr",
    "let_underscore_must_use",
    "let_underscore_untyped",
    "mem_forget",
    "allow_attributes",
    "float_cmp",
    "large_stack_arrays",
];

/// Verifies:
/// 1. Root `Cargo.toml` enforces all required `forbid` lints.
/// 2. Every workspace member inherits `[lints] workspace = true` with zero local
///    lint overrides (blocks E4).
/// 3. No ancestor `.cargo/config(.toml)` injects lint-suppressing rustflags such
///    as `--cap-lints` (defense-in-depth for E5).
pub(crate) fn run_manifest_and_config_guard(ws: &WorkspaceInfo) -> Result<(), String> {
    println!(
        "[reins 2/6] Verifying manifest lint inheritance & `.cargo/config` hygiene ({} member(s))...",
        ws.members.len()
    );

    let mut violations = Vec::new();
    check_root_manifest_lints(ws, &mut violations)?;

    if ws.is_workspace {
        for member in &ws.members {
            check_member_inherits_lints(
                &member.name,
                &member.rel_manifest_path,
                &member.manifest_path,
                &mut violations,
            )?;
        }
    }

    check_ancestor_cargo_configs(&ws.root, &mut violations)?;

    if !violations.is_empty() {
        return Err(format!(
            "Manifest / Cargo config governance check FAILED ({} violation(s)):\n{}",
            violations.len(),
            violations.join("\n")
        ));
    }

    println!(
        "  OK (root `forbid` lints intact, all {} member(s) inherit workspace lints, no rustflags lint-capping detected)",
        ws.members.len()
    );
    Ok(())
}

fn is_forbid_value(val: &TomlValue) -> bool {
    match val {
        TomlValue::String(s) => s == "forbid",
        TomlValue::Table(tbl) => tbl.get("level").and_then(TomlValue::as_str) == Some("forbid"),
        _ => false,
    }
}

fn check_root_manifest_lints(
    ws: &WorkspaceInfo,
    violations: &mut Vec<String>,
) -> Result<(), String> {
    let manifest_path = ws.root.join("Cargo.toml");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|err| format!("Failed to read `{}`: {err}", manifest_path.display()))?;
    let table: toml::Table = toml::from_str(&raw).map_err(|err| {
        format!(
            "Failed to parse `{}` as TOML: {err}",
            manifest_path.display()
        )
    })?;

    let lints_table = if ws.is_workspace {
        table
            .get("workspace")
            .and_then(TomlValue::as_table)
            .and_then(|w| w.get("lints"))
            .and_then(TomlValue::as_table)
    } else {
        table.get("lints").and_then(TomlValue::as_table)
    };

    let section_name = if ws.is_workspace {
        "[workspace.lints]"
    } else {
        "[lints]"
    };

    let Some(lints) = lints_table else {
        violations.push(format!(
            "  - Cargo.toml: missing `{section_name}` table required by rust-rattle-reins"
        ));
        return Ok(());
    };

    let rust_lints = lints.get("rust").and_then(TomlValue::as_table);
    for &lint in REQUIRED_FORBID_RUST_LINTS {
        let ok = rust_lints
            .and_then(|t| t.get(lint))
            .is_some_and(is_forbid_value);
        if !ok {
            violations.push(format!(
                "  - Cargo.toml: `{section_name}.rust.{lint}` must be set to \"forbid\""
            ));
        }
    }

    let clippy_lints = lints.get("clippy").and_then(TomlValue::as_table);
    for &lint in REQUIRED_FORBID_CLIPPY_LINTS {
        let ok = clippy_lints
            .and_then(|t| t.get(lint))
            .is_some_and(is_forbid_value);
        if !ok {
            violations.push(format!(
                "  - Cargo.toml: `{section_name}.clippy.{lint}` must be set to \"forbid\""
            ));
        }
    }

    Ok(())
}

fn check_member_inherits_lints(
    name: &str,
    rel_manifest: &str,
    manifest_path: &Path,
    violations: &mut Vec<String>,
) -> Result<(), String> {
    let raw = fs::read_to_string(manifest_path)
        .map_err(|err| format!("Failed to read `{}`: {err}", manifest_path.display()))?;
    let table: toml::Table = toml::from_str(&raw).map_err(|err| {
        format!(
            "Failed to parse `{}` as TOML: {err}",
            manifest_path.display()
        )
    })?;

    let Some(lints) = table.get("lints").and_then(TomlValue::as_table) else {
        violations.push(format!(
            "  - {rel_manifest} (member `{name}`): missing `[lints] workspace = true`"
        ));
        return Ok(());
    };

    let inherits = lints.get("workspace").and_then(TomlValue::as_bool) == Some(true);
    if !inherits {
        violations.push(format!(
            "  - {rel_manifest} (member `{name}`): `[lints]` must set `workspace = true`"
        ));
    }

    for key in lints.keys() {
        if key != "workspace" {
            violations.push(format!(
                "  - {rel_manifest} (member `{name}`): forbidden local `[lints.{key}]` override (must only inherit workspace lints)"
            ));
        }
    }

    Ok(())
}

fn check_ancestor_cargo_configs(root: &Path, violations: &mut Vec<String>) -> Result<(), String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut cur: Option<&Path> = Some(root);
    while let Some(dir) = cur {
        candidates.push(dir.join(".cargo").join("config.toml"));
        candidates.push(dir.join(".cargo").join("config"));
        cur = dir.parent();
    }

    if let Ok(cargo_home) = env::var("CARGO_HOME")
        && !cargo_home.trim().is_empty()
    {
        let home_dir = PathBuf::from(cargo_home);
        candidates.push(home_dir.join("config.toml"));
        candidates.push(home_dir.join("config"));
    }

    candidates.sort();
    candidates.dedup();

    for path in &candidates {
        if !path.is_file() {
            continue;
        }
        let raw = fs::read_to_string(path).map_err(|err| {
            format!(
                "Failed to read Cargo config `{}` (fail-closed): {err}",
                path.display()
            )
        })?;
        let table: toml::Table = toml::from_str(&raw).map_err(|err| {
            format!(
                "Failed to parse Cargo config `{}` as TOML (fail-closed): {err}",
                path.display()
            )
        })?;

        inspect_cargo_config_table(path, &table, violations);
    }

    Ok(())
}

fn inspect_cargo_config_table(path: &Path, table: &toml::Table, violations: &mut Vec<String>) {
    if let Some(build) = table.get("build").and_then(TomlValue::as_table)
        && let Some(flags) = build.get("rustflags")
    {
        check_rustflags_value(path, "build.rustflags", flags, violations);
    }

    if let Some(target_tbl) = table.get("target").and_then(TomlValue::as_table) {
        for (target_name, entry) in target_tbl {
            if let Some(entry_tbl) = entry.as_table()
                && let Some(flags) = entry_tbl.get("rustflags")
            {
                let label = format!("target.{target_name}.rustflags");
                check_rustflags_value(path, &label, flags, violations);
            }
        }
    }
}

fn check_rustflags_value(
    path: &Path,
    key_label: &str,
    value: &TomlValue,
    violations: &mut Vec<String>,
) {
    let flags: Vec<String> = match value {
        TomlValue::String(s) => s.split_whitespace().map(String::from).collect(),
        TomlValue::Array(arr) => arr
            .iter()
            .filter_map(TomlValue::as_str)
            .map(String::from)
            .collect(),
        _ => Vec::new(),
    };

    for flag in &flags {
        if flag == "--cap-lints"
            || flag.starts_with("--cap-lints=")
            || flag == "-A"
            || flag.starts_with("-A")
            || flag == "--allow"
            || flag.starts_with("--allow=")
        {
            violations.push(format!(
                "  - `{}` ({key_label}): contains lint-suppressing rustflag `{flag}` (blocked to prevent E5 bypass)",
                path.display()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cap_lints_in_parent_cargo_config() {
        let raw = r#"
            [build]
            rustflags = ["--cap-lints", "allow"]
        "#;
        let table: toml::Table = toml::from_str(raw).expect("parse config");
        let mut violations = Vec::new();
        inspect_cargo_config_table(
            Path::new("/parent/.cargo/config.toml"),
            &table,
            &mut violations,
        );
        assert!(
            !violations.is_empty(),
            "must detect --cap-lints in parent .cargo/config.toml"
        );
    }

    #[test]
    fn detects_member_manifest_detachment() {
        let pid = std::process::id();
        let tmp = env::temp_dir().join(format!("reins-manifest-test-{pid}"));
        if tmp.exists() {
            fs::remove_dir_all(&tmp).expect("cleanup temp dir");
        }
        fs::create_dir_all(&tmp).expect("create temp dir");

        let member_toml = tmp.join("Cargo.toml");
        fs::write(
            &member_toml,
            "[package]\nname = \"rogue\"\nversion = \"0.1.0\"\n[lints.rust]\nunsafe_code = \"allow\"\n",
        )
        .expect("write rogue manifest");

        let mut violations = Vec::new();
        check_member_inherits_lints(
            "rogue",
            "crates/rogue/Cargo.toml",
            &member_toml,
            &mut violations,
        )
        .expect("check completes");
        assert!(
            violations.len() >= 2,
            "must reject missing workspace=true and local lints.rust override: {violations:?}"
        );

        fs::remove_dir_all(&tmp).expect("remove temp dir");
    }
}
