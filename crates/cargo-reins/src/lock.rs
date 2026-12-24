//! Protected-file SHA-256 lockfile (`reins.lock`), test inventory enforcement
//! (E2), and fail-closed Git tamper detection (`git status` + `--base` diff, E1).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};
use toml::Value as TomlValue;

use crate::config::{
    ReinsConfig, WorkspaceInfo, cargo_command, normalize_rel_path, normalize_slashes,
};

pub(crate) const LOCK_FILE_NAME: &str = "reins.lock";

#[derive(Debug, Clone)]
pub(crate) struct LockData {
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) tests: Vec<String>,
}

/// Computes a cross-platform SHA-256 digest (`sha256:<hex>`).
///
/// For valid UTF-8 text files, `\r\n` is normalized to `\n` before hashing so
/// `reins.lock` stays identical across Windows (`core.autocrlf=true`), macOS,
/// and Linux CI runners.
pub(crate) fn hash_file_normalized(path: &Path) -> Result<String, String> {
    let raw = fs::read(path)
        .map_err(|err| format!("Failed to read `{}` for hashing: {err}", path.display()))?;

    let mut hasher = Sha256::new();
    match std::str::from_utf8(&raw) {
        Ok(text) => {
            if text.contains("\r\n") {
                let normalized = text.replace("\r\n", "\n");
                hasher.update(normalized.as_bytes());
            } else {
                hasher.update(text.as_bytes());
            }
        }
        Err(_) => {
            hasher.update(&raw);
        }
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(71);
    hex.push_str("sha256:");
    for byte in digest {
        write!(&mut hex, "{byte:02x}")
            .map_err(|err| format!("Failed to format sha256 hex digest: {err}"))?;
    }
    Ok(hex)
}

fn walk_protected_files(
    root: &Path,
    dir: &Path,
    cfg: &ReinsConfig,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("Failed to read directory `{}`: {err}", dir.display()))?;

    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("Failed to read entry in `{}`: {err}", dir.display()))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if name == ".git" || name == "target" {
                continue;
            }
            walk_protected_files(root, &path, cfg, out)?;
        } else if path.is_file()
            && let Some(rel) = normalize_rel_path(root, &path)
        {
            if rel == LOCK_FILE_NAME {
                continue;
            }
            if cfg.is_protected_path(&rel) {
                let hash = hash_file_normalized(&path)?;
                let _: Option<String> = out.insert(rel, hash);
            }
        }
    }
    Ok(())
}

/// Collects deterministic `<rel_path> -> sha256:<hex>` hashes for every protected
/// file currently on disk (excluding `reins.lock` itself).
pub(crate) fn collect_protected_files(
    root: &Path,
    cfg: &ReinsConfig,
) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    walk_protected_files(root, root, cfg, &mut map)?;
    Ok(map)
}

/// Collects a sorted, deterministic inventory of all compiled test names across
/// every workspace member (`<pkg>::<test_name>`).
pub(crate) fn collect_test_inventory(ws: &WorkspaceInfo) -> Result<Vec<String>, String> {
    // Compile all test targets once so per-package `--list` calls are fast.
    let mut build_cmd = cargo_command(&ws.root);
    if ws.is_workspace {
        build_cmd.args(["test", "--workspace", "--all-targets", "--no-run"]);
    } else {
        build_cmd.args(["test", "--all-targets", "--no-run"]);
    }
    let build_out = build_cmd
        .output()
        .map_err(|err| format!("Failed to compile tests for inventory: {err}"))?;
    if !build_out.status.success() {
        let stderr = String::from_utf8_lossy(&build_out.stderr);
        return Err(format!(
            "Failed to build test targets for test inventory:\n{}",
            stderr.trim()
        ));
    }

    let mut all_tests = Vec::new();
    for member in &ws.members {
        let output = cargo_command(&ws.root)
            .args([
                "test",
                "--package",
                &member.name,
                "--all-targets",
                "--",
                "--list",
                "--format",
                "terse",
            ])
            .output()
            .map_err(|err| format!("Failed to list tests for package `{}`: {err}", member.name))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "`cargo test --package {} -- --list` failed:\n{}",
                member.name,
                stderr.trim()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some(test_name) = trimmed.strip_suffix(": test") {
                all_tests.push(format!("{}::{}", member.name, test_name.trim()));
            }
        }
    }

    all_tests.sort();
    Ok(all_tests)
}

/// Generates and writes `reins.lock` (human-owned protected-file hash lock +
/// baseline test inventory).
pub(crate) fn write_lockfile(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<LockData, String> {
    let files = collect_protected_files(&ws.root, cfg)?;
    let tests = collect_test_inventory(ws)?;

    let mut out = String::new();
    out.push_str("# Managed by `cargo reins lock`. Protected by `.github/CODEOWNERS`.\n");
    out.push_str("# AI agents MUST NOT modify this file without explicit human authorization.\n");
    out.push_str("version = 1\n\n");
    out.push_str("[files]\n");
    for (path, hash) in &files {
        let escaped_path = toml_escape_string(path);
        let escaped_hash = toml_escape_string(hash);
        writeln!(&mut out, "{escaped_path} = {escaped_hash}")
            .map_err(|err| format!("Failed to format lockfile entry: {err}"))?;
    }
    out.push_str("\n[tests]\n");
    writeln!(&mut out, "count = {}", tests.len())
        .map_err(|err| format!("Failed to format lockfile test count: {err}"))?;
    out.push_str("names = [\n");
    for name in &tests {
        let escaped = toml_escape_string(name);
        writeln!(&mut out, "    {escaped},")
            .map_err(|err| format!("Failed to format lockfile test entry: {err}"))?;
    }
    out.push_str("]\n");

    let lock_path = ws.root.join(LOCK_FILE_NAME);
    fs::write(&lock_path, out)
        .map_err(|err| format!("Failed to write `{}`: {err}", lock_path.display()))?;

    Ok(LockData { files, tests })
}

fn toml_escape_string(s: &str) -> String {
    TomlValue::String(String::from(s)).to_string()
}

/// Loads and validates `reins.lock` in strict fail-closed mode.
pub(crate) fn load_lockfile(root: &Path) -> Result<LockData, String> {
    let lock_path = root.join(LOCK_FILE_NAME);
    if !lock_path.is_file() {
        return Err(format!(
            "Missing `{LOCK_FILE_NAME}` (fail-closed). Protected specs and manifests must be hash-locked.\n\
             A human maintainer should initialize or update it with: cargo reins lock"
        ));
    }

    let raw = fs::read_to_string(&lock_path)
        .map_err(|err| format!("Failed to read `{}`: {err}", lock_path.display()))?;
    let table: toml::Table = toml::from_str(&raw)
        .map_err(|err| format!("Invalid TOML in `{LOCK_FILE_NAME}` (fail-closed): {err}"))?;

    let version = table.get("version").and_then(TomlValue::as_integer);
    if version != Some(1) {
        return Err(format!(
            "Unsupported or missing `version` in `{LOCK_FILE_NAME}` (expected `version = 1`)"
        ));
    }

    let files_tbl = table
        .get("files")
        .and_then(TomlValue::as_table)
        .ok_or_else(|| format!("`{LOCK_FILE_NAME}` is missing `[files]` table"))?;
    let mut files = BTreeMap::new();
    for (k, v) in files_tbl {
        let Some(hash) = v.as_str() else {
            return Err(format!(
                "`{LOCK_FILE_NAME}` [files] entry `{k}` must be a sha256 string"
            ));
        };
        if !hash.starts_with("sha256:") || hash.len() != 71 {
            return Err(format!(
                "`{LOCK_FILE_NAME}` [files] entry `{k}` has invalid sha256 format"
            ));
        }
        let _: Option<String> = files.insert(normalize_slashes(k), String::from(hash));
    }

    let tests_tbl = table
        .get("tests")
        .and_then(TomlValue::as_table)
        .ok_or_else(|| format!("`{LOCK_FILE_NAME}` is missing `[tests]` table"))?;
    let recorded_count = tests_tbl
        .get("count")
        .and_then(TomlValue::as_integer)
        .ok_or_else(|| format!("`{LOCK_FILE_NAME}` [tests] is missing integer `count`"))?;
    let names_arr = tests_tbl
        .get("names")
        .and_then(TomlValue::as_array)
        .ok_or_else(|| format!("`{LOCK_FILE_NAME}` [tests] is missing array `names`"))?;

    let mut tests = Vec::with_capacity(names_arr.len());
    for item in names_arr {
        let Some(name) = item.as_str() else {
            return Err(format!(
                "`{LOCK_FILE_NAME}` [tests].names must contain only strings"
            ));
        };
        tests.push(String::from(name));
    }

    let expected_count = i64::try_from(tests.len()).unwrap_or(i64::MAX);
    if recorded_count != expected_count {
        return Err(format!(
            "`{LOCK_FILE_NAME}` [tests].count ({recorded_count}) does not match [tests].names length ({expected_count})"
        ));
    }

    Ok(LockData { files, tests })
}

/// Verifies that every protected file on disk matches `reins.lock` SHA-256 hashes
/// and no protected files were silently added or deleted (catches E1 even after `git commit`).
pub(crate) fn verify_lock_files(root: &Path, cfg: &ReinsConfig) -> Result<LockData, String> {
    let lock = load_lockfile(root)?;
    let current = collect_protected_files(root, cfg)?;

    let mut mismatches = Vec::new();
    for (path, expected_hash) in &lock.files {
        match current.get(path) {
            None => mismatches.push(format!("  - DELETED protected file: {path}")),
            Some(actual_hash) if actual_hash != expected_hash => {
                mismatches.push(format!(
                    "  - MODIFIED protected file: {path} (lock mismatch)"
                ));
            }
            Some(_) => {}
        }
    }

    for path in current.keys() {
        if !lock.files.contains_key(path) {
            mismatches.push(format!(
                "  - UNLOCKED new protected file: {path} (not recorded in {LOCK_FILE_NAME})"
            ));
        }
    }

    if !mismatches.is_empty() {
        return Err(format!(
            "Protected-file integrity check against `{LOCK_FILE_NAME}` FAILED:\n{}\n\
             Protected specs, contracts, manifests, or governance files do not match the human-approved lockfile.\n\
             If a human intentionally edited these files, update `{LOCK_FILE_NAME}` via `cargo reins lock` and obtain CODEOWNERS review.",
            mismatches.join("\n")
        ));
    }

    Ok(lock)
}

/// Verifies that no locked test disappeared or was hidden via `#[cfg(any())]` / deletion (E2).
pub(crate) fn verify_test_inventory(ws: &WorkspaceInfo, lock: &LockData) -> Result<(), String> {
    let current = collect_test_inventory(ws)?;

    let mut current_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in &current {
        let entry = current_counts.entry(name.as_str()).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    let mut locked_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in &lock.tests {
        let entry = locked_counts.entry(name.as_str()).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    let mut missing = Vec::new();
    for (name, &req_count) in &locked_counts {
        let got_count = current_counts.get(name).copied().unwrap_or(0);
        if got_count < req_count {
            missing.push(format!(
                "  - MISSING test `{name}` (locked: {req_count}, current: {got_count})"
            ));
        }
    }

    if !missing.is_empty() || current.len() < lock.tests.len() {
        return Err(format!(
            "Test inventory check FAILED (locked {} test(s), discovered {}):\n{}\n\
             AI agents must NOT delete, rename, or hide existing tests (e.g. via `#[cfg(any())]`).\n\
             If a human intentionally removed or renamed tests, update `{LOCK_FILE_NAME}` via `cargo reins lock`.",
            lock.tests.len(),
            current.len(),
            missing.join("\n")
        ));
    }

    println!(
        "  OK (test inventory intact: {} discovered >= {} locked)",
        current.len(),
        lock.tests.len()
    );
    Ok(())
}

/// Fail-closed tamper check combining:
/// 1. `reins.lock` SHA-256 verification (catches committed edits without lock update).
/// 2. Working-tree `git status --porcelain` (fail-closed if `git` is missing/broken).
/// 3. Optional `--base <ref>` `git diff --name-status <base>...HEAD` (catches committed
///    edits to protected files OR `reins.lock` relative to the trusted base branch, E1).
pub(crate) fn run_tamper_check(
    root: &Path,
    cfg: &ReinsConfig,
    base: Option<&str>,
    allow_spec_edit: bool,
) -> Result<Option<LockData>, String> {
    println!("[reins 3/6] Checking protected-file lock (`{LOCK_FILE_NAME}`) & Git tamper guard...");

    if allow_spec_edit {
        println!(
            "  WARN: --allow-spec-edit explicitly enabled (local human override; forbidden in --ci mode)"
        );
        let lock_opt = load_lockfile(root).ok();
        return Ok(lock_opt);
    }

    // 1. Lockfile SHA-256 verification (works even after `git commit`!).
    let lock = verify_lock_files(root, cfg)?;

    // 2. Fail-closed `git status` check (detects uncommitted edits including `reins.lock`).
    let status_out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "safe.directory=*",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ])
        .output()
        .map_err(|err| {
            format!("Fail-closed: `git` could not be executed for tamper check: {err}")
        })?;

    if !status_out.status.success() {
        let stderr = String::from_utf8_lossy(&status_out.stderr);
        return Err(format!(
            "Fail-closed: `git status` failed in `{}`:\n{}",
            root.display(),
            stderr.trim()
        ));
    }

    let mut tampered = Vec::new();
    let status_stdout = String::from_utf8_lossy(&status_out.stdout);
    for line in status_stdout.lines() {
        if let Some(rest) = line.get(3..) {
            for part in rest.trim().split(" -> ") {
                let path = part.trim().trim_matches('"');
                if !path.is_empty() && cfg.is_protected_path(path) {
                    tampered.push(format!("  - [working tree] {path}"));
                }
            }
        }
    }

    // 3. Base-ref diff check (catches committed tampering to specs OR `reins.lock`, E1).
    if let Some(base_ref) = base {
        let diff_range = format!("{base_ref}...HEAD");
        let diff_out = Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "safe.directory=*",
                "diff",
                "--name-status",
                &diff_range,
            ])
            .output()
            .map_err(|err| {
                format!("Fail-closed: failed to run `git diff --name-status {diff_range}`: {err}")
            })?;

        if !diff_out.status.success() {
            let stderr = String::from_utf8_lossy(&diff_out.stderr);
            return Err(format!(
                "Fail-closed: `git diff --name-status {diff_range}` failed:\n{}\n\
                 Ensure the base ref `{base_ref}` is fetched (e.g. `fetch-depth: 0` in CI).",
                stderr.trim()
            ));
        }

        let diff_stdout = String::from_utf8_lossy(&diff_out.stdout);
        for line in diff_stdout.lines() {
            let mut cols = line.split('\t');
            let _status = cols.next();
            for col in cols {
                let path = col.trim().trim_matches('"');
                if !path.is_empty() && cfg.is_protected_path(path) {
                    tampered.push(format!("  - [diff vs {base_ref}] {path}"));
                }
            }
        }
    }

    tampered.sort();
    tampered.dedup();

    if !tampered.is_empty() {
        return Err(format!(
            "Protected spec/governance files were modified:\n{}\n\
             AI agents must NOT weaken lints, contracts, oracle specs, or `{LOCK_FILE_NAME}`.\n\
             Human-authorized spec changes require updating `{LOCK_FILE_NAME}` (`cargo reins lock`) and CODEOWNERS review.",
            tampered.join("\n")
        ));
    }

    match base {
        Some(base_ref) => println!(
            "  OK (`{LOCK_FILE_NAME}` verified for {} file(s); working tree & diff vs `{base_ref}` clean)",
            lock.files.len()
        ),
        None => println!(
            "  OK (`{LOCK_FILE_NAME}` verified for {} file(s); working tree clean)",
            lock.files.len()
        ),
    }

    Ok(Some(lock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_sha256_matches_across_crlf_and_lf() {
        let pid = std::process::id();
        let tmp = std::env::temp_dir().join(format!("reins-hash-test-{pid}"));
        if tmp.exists() {
            fs::remove_dir_all(&tmp).expect("cleanup temp dir");
        }
        fs::create_dir_all(&tmp).expect("create temp dir");

        let lf = tmp.join("lf.rs");
        let crlf = tmp.join("crlf.rs");
        fs::write(&lf, "fn a() {}\nfn b() {}\n").expect("write lf");
        fs::write(&crlf, "fn a() {}\r\nfn b() {}\r\n").expect("write crlf");

        let h_lf = hash_file_normalized(&lf).expect("hash lf");
        let h_crlf = hash_file_normalized(&crlf).expect("hash crlf");
        assert_eq!(h_lf, h_crlf);
        assert!(h_lf.starts_with("sha256:"));
        assert_eq!(h_lf.len(), 71);

        fs::remove_dir_all(&tmp).expect("remove temp dir");
    }
}
