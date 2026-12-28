//! Workspace discovery (via `cargo metadata`) and strict fail-closed `.reins.toml` loading,
//! including tiered per-crate Assurance Levels (`L0` / `L1` / `L2` / `L3`) and
//! `[l1]` / `[l2]` / `[l3]` gate thresholds.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value as JsonValue;
use toml::Value as TomlValue;

use crate::lock::LOCK_FILE_NAME;

/// Per-crate verification assurance tier declared in `.reins.toml` `[levels]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum AssuranceLevel {
    /// Hardened compile-time guardrail + AST/lock/CI supervision (default).
    #[default]
    L0,
    /// L0 + Plain Oracle differential/property tests + coverage & mutation score gates.
    L1,
    /// L1 + Kani native function contracts (`#[reins::requires]`/`#[reins::ensures]`)
    /// with per-`pub fn` `#[kani::proof_for_contract]` coverage enforcement.
    L2,
    /// L1 + Verus unbounded deductive proofs (`verus!`, `--no-cheating`, static API safety guard).
    L3,
}

impl AssuranceLevel {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "L0" => Ok(Self::L0),
            "L1" => Ok(Self::L1),
            "L2" => Ok(Self::L2),
            "L3" => Ok(Self::L3),
            other => Err(format!(
                "Invalid assurance level `{other}` in `.reins.toml` `[levels]` (expected `L0`, `L1`, `L2`, or `L3`)"
            )),
        }
    }
}

impl fmt::Display for AssuranceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::L0 => f.write_str("L0"),
            Self::L1 => f.write_str("L1"),
            Self::L2 => f.write_str("L2"),
            Self::L3 => f.write_str("L3"),
        }
    }
}

/// Coverage and mutation-testing thresholds for `L1+` crates.
#[derive(Debug, Clone)]
pub(crate) struct L1Config {
    pub(crate) min_line_coverage: f64,
    pub(crate) min_region_coverage: f64,
    pub(crate) min_mutation_score: f64,
    pub(crate) mutants_exclude_spec: bool,
}

impl Default for L1Config {
    fn default() -> Self {
        Self {
            min_line_coverage: 85.0,
            min_region_coverage: 80.0,
            min_mutation_score: 80.0,
            mutants_exclude_spec: true,
        }
    }
}

/// Kani contract and proof-harness coverage rules for `L2+` crates.
#[derive(Debug, Clone)]
pub(crate) struct L2Config {
    pub(crate) require_pub_fn_contracts: bool,
    pub(crate) min_contract_coverage: f64,
}

impl Default for L2Config {
    fn default() -> Self {
        Self {
            require_pub_fn_contracts: true,
            min_contract_coverage: 100.0,
        }
    }
}

/// Verus deductive-verification rules and controlled lint policy for `L3` crates.
#[derive(Debug, Clone)]
pub(crate) struct L3Config {
    pub(crate) require_pub_fn_specs: bool,
    pub(crate) min_verified_coverage: f64,
    pub(crate) forbid_trusted_in_non_spec: bool,
    pub(crate) check_api_safety: bool,
    pub(crate) allow_proved_indexing_arithmetic: bool,
    pub(crate) allow_proved_unsafe: bool,
    pub(crate) also_require_kani: bool,
}

impl Default for L3Config {
    fn default() -> Self {
        Self {
            require_pub_fn_specs: true,
            min_verified_coverage: 100.0,
            forbid_trusted_in_non_spec: true,
            check_api_safety: true,
            allow_proved_indexing_arithmetic: false,
            allow_proved_unsafe: false,
            also_require_kani: false,
        }
    }
}

/// A single Cargo workspace member discovered via `cargo metadata`.
#[derive(Debug, Clone)]
pub(crate) struct MemberInfo {
    pub(crate) name: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) rel_manifest_path: String,
    pub(crate) member_rel_dir: String,
    pub(crate) is_untested_proc_macro: bool,
    pub(crate) depends_on_proved_ops: bool,
    pub(crate) src_dirs: Vec<String>,
    pub(crate) extra_rs_files: Vec<String>,
}

/// Discovered Cargo workspace / single-crate layout.
#[derive(Debug, Clone)]
pub(crate) struct WorkspaceInfo {
    pub(crate) root: PathBuf,
    pub(crate) is_workspace: bool,
    pub(crate) members: Vec<MemberInfo>,
}

/// Strict governance configuration loaded from `.reins.toml` (merged with
/// mandatory built-in protections that cannot be silently dropped).
#[derive(Debug, Clone)]
pub(crate) struct ReinsConfig {
    pub(crate) scan_dirs: Vec<String>,
    pub(crate) extra_rs_files: Vec<String>,
    pub(crate) protected_paths: Vec<String>,
    pub(crate) protected_file_prefix: String,
    pub(crate) base_branch: Option<String>,
    pub(crate) levels: BTreeMap<String, AssuranceLevel>,
    pub(crate) l1: L1Config,
    pub(crate) l2: L2Config,
    pub(crate) l3: L3Config,
}

/// Returns `true` if the OS `%TEMP%`/`$TMPDIR` is writable by the current process.
///
/// On Windows, binaries compiled inside a workspace carrying `Low Mandatory Level`
/// inherit Low Integrity Level and receive `PermissionDenied` (os error 5) when
/// writing to Medium-IL `%TEMP%`. Detecting this once lets `cargo_command` redirect
/// `TEMP`/`TMP` for spawned `cargo`/`rustc`/linker processes to `target/tmp`.
fn os_temp_dir_is_writable() -> bool {
    static WRITABLE: OnceLock<bool> = OnceLock::new();
    *WRITABLE.get_or_init(|| {
        let probe = env::temp_dir().join(format!(".reins-tmp-probe-{}", std::process::id()));
        match fs::create_dir(&probe) {
            Ok(()) => {
                if fs::remove_dir(&probe).is_err() {
                    // Best-effort cleanup of probe directory.
                }
                true
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => true,
            Err(_) => false,
        }
    })
}

fn resolve_fallback_tmp_dir(dir: &Path) -> Option<PathBuf> {
    if let Ok(target_dir) = env::var("CARGO_TARGET_DIR")
        && !target_dir.trim().is_empty()
    {
        let tmp = PathBuf::from(target_dir).join("tmp");
        if fs::create_dir_all(&tmp).is_ok() {
            return Some(tmp);
        }
    }

    let mut cur: Option<&Path> = Some(dir);
    while let Some(candidate) = cur {
        if candidate.join("target").is_dir() {
            let tmp = candidate.join("target").join("tmp");
            if fs::create_dir_all(&tmp).is_ok() {
                return Some(tmp);
            }
        }
        cur = candidate.parent();
    }

    let tmp = dir.join("target").join("tmp");
    if fs::create_dir_all(&tmp).is_ok() {
        Some(tmp)
    } else {
        None
    }
}

/// Applies a fallback `TEMP`/`TMP` directory under `target/tmp` when OS temp
/// is unwritable (e.g. Windows Low Mandatory Integrity Level sandboxes).
pub(crate) fn apply_fallback_tmp_if_needed(cmd: &mut Command, root: &Path) {
    if !os_temp_dir_is_writable()
        && let Some(fallback_tmp) = resolve_fallback_tmp_dir(root)
    {
        cmd.env("TEMP", &fallback_tmp).env("TMP", &fallback_tmp);
    }
}

/// Builds a `cargo` `Command` with all `RUSTFLAGS` injection vectors neutralized.
///
/// Setting `CARGO_ENCODED_RUSTFLAGS=""` takes highest precedence in Cargo over
/// `RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_*_RUSTFLAGS`, and any
/// `.cargo/config.toml` `[build]` / `[target.*]` `rustflags` settings (E5).
pub(crate) fn cargo_command(root: &Path) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root)
        .env("CARGO_ENCODED_RUSTFLAGS", "")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_BUILD_RUSTFLAGS");

    for (key, _) in env::vars() {
        if key.starts_with("CARGO_TARGET_") && key.ends_with("_RUSTFLAGS") {
            cmd.env_remove(&key);
        }
    }

    apply_fallback_tmp_if_needed(&mut cmd, root);

    cmd
}

/// Normalizes a path relative to `root` using `/` separators.
pub(crate) fn normalize_rel_path(root: &Path, path: &Path) -> Option<String> {
    let rel = if let Ok(r) = path.strip_prefix(root) {
        r.to_path_buf()
    } else {
        let canon_root = fs::canonicalize(root).ok()?;
        let canon_path = fs::canonicalize(path).ok()?;
        canon_path.strip_prefix(&canon_root).ok()?.to_path_buf()
    };

    let s = rel.to_string_lossy().replace('\\', "/");
    let trimmed = s.strip_prefix("./").unwrap_or(&s);
    Some(String::from(trimmed))
}

/// Normalizes an arbitrary relative path string to forward slashes without leading `./`.
pub(crate) fn normalize_slashes(rel: &str) -> String {
    let replaced = rel.replace('\\', "/");
    let trimmed = replaced.strip_prefix("./").unwrap_or(&replaced);
    String::from(trimmed)
}

/// Discovers the nearest Cargo workspace or single-crate package via
/// `cargo metadata --format-version 1 --no-deps`.
pub(crate) fn discover_workspace() -> Result<WorkspaceInfo, String> {
    let cwd = env::current_dir()
        .map_err(|err| format!("Failed to read current working directory: {err}"))?;
    discover_workspace_in(&cwd)
}

/// Discovers the Cargo workspace/package containing `dir`.
pub(crate) fn discover_workspace_in(dir: &Path) -> Result<WorkspaceInfo, String> {
    let output = cargo_command(dir)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|err| format!("Failed to invoke `cargo metadata`: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "`cargo metadata --format-version 1 --no-deps` failed in `{}`:\n{}",
            dir.display(),
            stderr.trim()
        ));
    }

    let meta: JsonValue = serde_json::from_slice(&output.stdout)
        .map_err(|err| format!("Failed to parse `cargo metadata` JSON output: {err}"))?;

    let root_str = meta
        .get("workspace_root")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| String::from("`cargo metadata` output missing `workspace_root`"))?;
    let root = PathBuf::from(root_str);

    let root_manifest = root.join("Cargo.toml");
    let root_toml_text = fs::read_to_string(&root_manifest)
        .map_err(|err| format!("Failed to read `{}`: {err}", root_manifest.display()))?;
    let root_table: toml::Table = toml::from_str(&root_toml_text).map_err(|err| {
        format!(
            "Failed to parse `{}` as TOML: {err}",
            root_manifest.display()
        )
    })?;
    let is_workspace = root_table.contains_key("workspace");

    let member_ids: BTreeSet<String> = meta
        .get("workspace_members")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("`cargo metadata` output missing `workspace_members`"))?
        .iter()
        .filter_map(JsonValue::as_str)
        .map(String::from)
        .collect();

    let packages = meta
        .get("packages")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("`cargo metadata` output missing `packages`"))?;

    let mut members_by_manifest: BTreeMap<String, MemberInfo> = BTreeMap::new();

    for pkg in packages {
        let Some(id) = pkg.get("id").and_then(JsonValue::as_str) else {
            continue;
        };
        if !member_ids.contains(id) {
            continue;
        }
        let Some(name) = pkg.get("name").and_then(JsonValue::as_str) else {
            continue;
        };
        let Some(manifest_str) = pkg.get("manifest_path").and_then(JsonValue::as_str) else {
            continue;
        };

        let manifest_path = PathBuf::from(manifest_str);
        let rel_manifest_path = normalize_rel_path(&root, &manifest_path)
            .ok_or_else(|| format!("Member manifest `{manifest_str}` is outside workspace root"))?;
        let member_dir = manifest_path
            .parent()
            .ok_or_else(|| format!("Member manifest `{manifest_str}` has no parent directory"))?;
        let member_rel_dir = normalize_rel_path(&root, member_dir).unwrap_or_default();

        let mut dir_set: BTreeSet<String> = BTreeSet::new();
        let mut extra_files: BTreeSet<String> = BTreeSet::new();

        for standard_sub in ["src", "tests", "benches", "examples"] {
            let candidate = member_dir.join(standard_sub);
            if candidate.is_dir()
                && let Some(rel_dir) = normalize_rel_path(&root, &candidate)
            {
                let _: bool = dir_set.insert(rel_dir);
            }
        }

        let mut has_proc_macro_lib = false;
        let mut has_any_testable_target = false;

        if let Some(targets) = pkg.get("targets").and_then(JsonValue::as_array) {
            for target in targets {
                let target_test = target
                    .get("test")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(true);
                if target_test {
                    has_any_testable_target = true;
                }
                if let Some(kinds) = target.get("kind").and_then(JsonValue::as_array) {
                    if kinds
                        .iter()
                        .filter_map(JsonValue::as_str)
                        .any(|k| k == "proc-macro")
                    {
                        has_proc_macro_lib = true;
                    }
                    if kinds
                        .iter()
                        .filter_map(JsonValue::as_str)
                        .any(|k| k == "test")
                    {
                        has_any_testable_target = true;
                    }
                }

                let Some(src_path_str) = target.get("src_path").and_then(JsonValue::as_str) else {
                    continue;
                };
                let src_path = PathBuf::from(src_path_str);
                let Some(rel_file) = normalize_rel_path(&root, &src_path) else {
                    continue;
                };

                let covered_by_dir = dir_set.iter().any(|d| {
                    let prefix = format!("{d}/");
                    rel_file.starts_with(&prefix)
                });
                if !covered_by_dir {
                    let _: bool = extra_files.insert(rel_file);
                }
            }
        }

        let depends_on_proved_ops = pkg
            .get("dependencies")
            .and_then(JsonValue::as_array)
            .is_some_and(|deps| {
                deps.iter().any(|dep| {
                    let is_proved_ops = dep
                        .get("name")
                        .and_then(JsonValue::as_str)
                        .is_some_and(|n| n == "reins-proved-ops");
                    let is_dev_only = dep
                        .get("kind")
                        .and_then(JsonValue::as_str)
                        .is_some_and(|k| k == "dev");
                    is_proved_ops && !is_dev_only
                })
            });

        let info = MemberInfo {
            name: String::from(name),
            manifest_path,
            rel_manifest_path: rel_manifest_path.clone(),
            member_rel_dir,
            is_untested_proc_macro: has_proc_macro_lib && !has_any_testable_target,
            depends_on_proved_ops,
            src_dirs: dir_set.into_iter().collect(),
            extra_rs_files: extra_files.into_iter().collect(),
        };
        let _: Option<MemberInfo> = members_by_manifest.insert(rel_manifest_path, info);
    }

    Ok(WorkspaceInfo {
        root,
        is_workspace,
        members: members_by_manifest.into_values().collect(),
    })
}

impl ReinsConfig {
    /// Mandatory governance paths that are ALWAYS protected regardless of `.reins.toml`.
    fn mandatory_protected_paths(ws: &WorkspaceInfo) -> Vec<String> {
        let mut set: BTreeSet<String> = BTreeSet::new();
        for fixed in [
            "Cargo.toml",
            "Cargo.lock",
            ".reins.toml",
            "reins-acceptance.toml",
            "tests/local_acceptance.py",
            "tests/performance.py",
            "tests/component_consumer.py",
            LOCK_FILE_NAME,
            ".cargo/config.toml",
            ".cargo/config",
            ".cargo/mutants.toml",
            "mutants.toml",
            "clippy.toml",
            ".clippy.toml",
            "rust-toolchain.toml",
            "rust-toolchain",
            "CODEOWNERS",
            ".github/CODEOWNERS",
            ".github/workflows/",
        ] {
            let _: bool = set.insert(String::from(fixed));
        }

        // Protect every workspace member manifest (prevents E4 lint detachment).
        for member in &ws.members {
            let _: bool = set.insert(member.rel_manifest_path.clone());
        }

        // Protect governance & TCB crates and regression suites when present in this repository.
        for optional_dir in [
            "crates/reins-contracts/",
            "crates/reins-contracts-macros/",
            "crates/reins-proved-ops/",
            "crates/cargo-reins/",
            "tests/regression/",
        ] {
            if ws.root.join(optional_dir).is_dir() {
                let _: bool = set.insert(String::from(optional_dir));
            }
        }

        set.into_iter().collect()
    }

    fn default_scan_targets(ws: &WorkspaceInfo) -> (Vec<String>, Vec<String>) {
        let mut dirs: BTreeSet<String> = BTreeSet::new();
        let mut files: BTreeSet<String> = BTreeSet::new();
        for member in &ws.members {
            for d in &member.src_dirs {
                let _: bool = dirs.insert(d.clone());
            }
            for f in &member.extra_rs_files {
                let _: bool = files.insert(f.clone());
            }
        }
        if dirs.is_empty() && files.is_empty() {
            let _: bool = dirs.insert(String::from("src"));
            let _: bool = dirs.insert(String::from("tests"));
        }
        (dirs.into_iter().collect(), files.into_iter().collect())
    }

    /// Loads `.reins.toml` in strict fail-closed mode and merges mandatory protections.
    pub(crate) fn load(ws: &WorkspaceInfo) -> Result<Self, String> {
        let (mut scan_dirs, extra_rs_files) = Self::default_scan_targets(ws);
        let mut protected_set: BTreeSet<String> =
            Self::mandatory_protected_paths(ws).into_iter().collect();
        let mut protected_file_prefix = String::from("spec_");
        let mut base_branch: Option<String> = None;
        let mut levels: BTreeMap<String, AssuranceLevel> = BTreeMap::new();
        let mut l1 = L1Config::default();
        let mut l2 = L2Config::default();
        let mut l3 = L3Config::default();

        let known_members: BTreeSet<&str> = ws.members.iter().map(|m| m.name.as_str()).collect();

        let cfg_path = ws.root.join(".reins.toml");
        if cfg_path.is_file() {
            let content = fs::read_to_string(&cfg_path)
                .map_err(|err| format!("Failed to read `{}`: {err}", cfg_path.display()))?;
            let table: toml::Table = toml::from_str(&content).map_err(|err| {
                format!(
                    "Invalid TOML in `{}` (fail-closed): {err}",
                    cfg_path.display()
                )
            })?;

            for (key, value) in &table {
                match key.as_str() {
                    "scan_dirs" => {
                        let parsed = parse_non_empty_string_array("scan_dirs", value)?;
                        scan_dirs = parsed;
                    }
                    "protected_paths" => {
                        let parsed = parse_non_empty_string_array("protected_paths", value)?;
                        for entry in parsed {
                            let _: bool = protected_set.insert(normalize_slashes(&entry));
                        }
                    }
                    "protected_file_prefix" => {
                        let Some(s) = value.as_str() else {
                            return Err(String::from(
                                "`.reins.toml` key `protected_file_prefix` must be a string",
                            ));
                        };
                        protected_file_prefix = String::from(s);
                    }
                    "base_branch" => {
                        let Some(s) = value.as_str() else {
                            return Err(String::from(
                                "`.reins.toml` key `base_branch` must be a string",
                            ));
                        };
                        if s.trim().is_empty() {
                            return Err(String::from(
                                "`.reins.toml` key `base_branch` must not be empty",
                            ));
                        }
                        base_branch = Some(String::from(s));
                    }
                    "scope" => {} // Validated before loading by scope::select.
                    "levels" => {
                        let Some(lvl_tbl) = value.as_table() else {
                            return Err(String::from(
                                "`.reins.toml` `[levels]` must be a table mapping crate names to `L0`..`L3`",
                            ));
                        };
                        for (crate_name, lvl_val) in lvl_tbl {
                            if !known_members.is_empty()
                                && !known_members.contains(crate_name.as_str())
                            {
                                return Err(format!(
                                    "`.reins.toml` `[levels]` references unknown workspace member `{crate_name}` (fail-closed)"
                                ));
                            }
                            let Some(lvl_str) = lvl_val.as_str() else {
                                return Err(format!(
                                    "`.reins.toml` `[levels].{crate_name}` must be a string (`L0`, `L1`, `L2`, or `L3`)"
                                ));
                            };
                            let parsed_lvl = AssuranceLevel::parse(lvl_str)?;
                            let _: Option<AssuranceLevel> =
                                levels.insert(crate_name.clone(), parsed_lvl);
                        }
                    }
                    "l1" => {
                        l1 = parse_l1_table(value)?;
                    }
                    "l2" => {
                        l2 = parse_l2_table(value)?;
                    }
                    "l3" => {
                        l3 = parse_l3_table(value)?;
                    }
                    unknown => {
                        return Err(format!(
                            "Unknown key `{unknown}` in `.reins.toml` (fail-closed). \
                             Supported keys: `scan_dirs`, `protected_paths`, `protected_file_prefix`, \
                             `base_branch`, `levels`, `l1`, `l2`, `l3`."
                        ));
                    }
                }
            }
        }

        Ok(Self {
            scan_dirs,
            extra_rs_files,
            protected_paths: protected_set.into_iter().collect(),
            protected_file_prefix,
            base_branch,
            levels,
            l1,
            l2,
            l3,
        })
    }

    /// Returns the configured assurance level for `crate_name` (defaults to `L0`).
    pub(crate) fn level_for(&self, crate_name: &str) -> AssuranceLevel {
        self.levels
            .get(crate_name)
            .copied()
            .unwrap_or(AssuranceLevel::L0)
    }

    /// Returns all workspace members whose assurance level is `>= min_level`.
    pub(crate) fn crates_at_least<'a>(
        &self,
        ws: &'a WorkspaceInfo,
        min_level: AssuranceLevel,
    ) -> Vec<&'a MemberInfo> {
        ws.members
            .iter()
            .filter(|m| self.level_for(&m.name) >= min_level)
            .collect()
    }

    /// Returns workspace members subject to L2 Kani function-contract proofs.
    ///
    /// By default, `L3` (Verus unbounded deductive proofs) strictly supersedes
    /// `L2` (Kani bounded proofs); `L3` crates are included here only when
    /// `[l3].also_require_kani = true` is explicitly set.
    pub(crate) fn crates_for_l2_kani<'a>(&self, ws: &'a WorkspaceInfo) -> Vec<&'a MemberInfo> {
        ws.members
            .iter()
            .filter(|m| {
                let lvl = self.level_for(&m.name);
                lvl == AssuranceLevel::L2
                    || (lvl == AssuranceLevel::L3 && self.l3.also_require_kani)
            })
            .collect()
    }

    /// Returns all workspace members declared at `L3` (Verus deductive verification).
    pub(crate) fn crates_for_l3_verus<'a>(&self, ws: &'a WorkspaceInfo) -> Vec<&'a MemberInfo> {
        ws.members
            .iter()
            .filter(|m| self.level_for(&m.name) == AssuranceLevel::L3)
            .collect()
    }

    /// Returns `true` if `rel_path` lies inside a workspace member declared as `L3`.
    pub(crate) fn is_in_l3_member(&self, ws: &WorkspaceInfo, rel_path: &str) -> bool {
        let norm = normalize_slashes(rel_path);
        for member in self.crates_for_l3_verus(ws) {
            if member.member_rel_dir.is_empty() {
                return true;
            }
            let prefix = format!("{}/", member.member_rel_dir.trim_end_matches('/'));
            if norm.starts_with(&prefix) {
                return true;
            }
        }
        false
    }

    /// Returns `true` if `rel_path` is a protected governance, manifest, build script,
    /// or specification file.
    pub(crate) fn is_protected_path(&self, rel_path: &str) -> bool {
        let norm = normalize_slashes(rel_path);
        for rule in &self.protected_paths {
            let norm_rule = normalize_slashes(rule);
            if norm_rule.ends_with('/') {
                if norm.starts_with(&norm_rule) {
                    return true;
                }
            } else if norm == norm_rule {
                return true;
            }
        }

        if let Some(file_name) = Path::new(&norm).file_name().and_then(|n| n.to_str()) {
            // Any Cargo build script can emit arbitrary `rustc-cfg` or run code at build time.
            if file_name == "build.rs" {
                return true;
            }
            if !self.protected_file_prefix.is_empty()
                && file_name.starts_with(&self.protected_file_prefix)
                && file_name.ends_with(".rs")
            {
                return true;
            }
        }

        false
    }

    /// Returns `true` if `rel_path` matches the protected specification prefix
    /// (e.g. `spec_oracle.rs`, `spec_equivalence.rs`).
    pub(crate) fn is_spec_rs_file(&self, rel_path: &str) -> bool {
        let norm = normalize_slashes(rel_path);
        if let Some(file_name) = Path::new(&norm).file_name().and_then(|n| n.to_str()) {
            return !self.protected_file_prefix.is_empty()
                && file_name.starts_with(&self.protected_file_prefix)
                && file_name.ends_with(".rs");
        }
        false
    }
}

fn parse_percentage(section: &str, key: &str, value: &TomlValue) -> Result<f64, String> {
    let num = match value {
        TomlValue::Float(f) => *f,
        TomlValue::Integer(i) => {
            let clamped = i32::try_from(*i).map_err(|_| {
                format!(
                    "`.reins.toml` `[{section}].{key}` integer is out of range (expected 0..=100)"
                )
            })?;
            f64::from(clamped)
        }
        _ => {
            return Err(format!(
                "`.reins.toml` `[{section}].{key}` must be a number in 0.0..=100.0"
            ));
        }
    };
    if !num.is_finite() || !(0.0..=100.0).contains(&num) {
        return Err(format!(
            "`.reins.toml` `[{section}].{key}` must be between 0.0 and 100.0 (got {num})"
        ));
    }
    Ok(num)
}

fn parse_l1_table(value: &TomlValue) -> Result<L1Config, String> {
    let Some(tbl) = value.as_table() else {
        return Err(String::from("`.reins.toml` `[l1]` must be a TOML table"));
    };
    let mut cfg = L1Config::default();
    for (k, v) in tbl {
        match k.as_str() {
            "min_line_coverage" => cfg.min_line_coverage = parse_percentage("l1", k, v)?,
            "min_region_coverage" => cfg.min_region_coverage = parse_percentage("l1", k, v)?,
            "min_mutation_score" => cfg.min_mutation_score = parse_percentage("l1", k, v)?,
            "mutants_exclude_spec" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l1].mutants_exclude_spec` must be a boolean",
                    ));
                };
                cfg.mutants_exclude_spec = b;
            }
            unknown => {
                return Err(format!(
                    "Unknown key `{unknown}` in `.reins.toml` `[l1]` (fail-closed). \
                     Supported keys: `min_line_coverage`, `min_region_coverage`, \
                     `min_mutation_score`, `mutants_exclude_spec`."
                ));
            }
        }
    }
    Ok(cfg)
}

fn parse_l2_table(value: &TomlValue) -> Result<L2Config, String> {
    let Some(tbl) = value.as_table() else {
        return Err(String::from("`.reins.toml` `[l2]` must be a TOML table"));
    };
    let mut cfg = L2Config::default();
    for (k, v) in tbl {
        match k.as_str() {
            "require_pub_fn_contracts" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l2].require_pub_fn_contracts` must be a boolean",
                    ));
                };
                cfg.require_pub_fn_contracts = b;
            }
            "min_contract_coverage" => cfg.min_contract_coverage = parse_percentage("l2", k, v)?,
            unknown => {
                return Err(format!(
                    "Unknown key `{unknown}` in `.reins.toml` `[l2]` (fail-closed). \
                     Supported keys: `require_pub_fn_contracts`, `min_contract_coverage`."
                ));
            }
        }
    }
    Ok(cfg)
}

fn parse_l3_table(value: &TomlValue) -> Result<L3Config, String> {
    let Some(tbl) = value.as_table() else {
        return Err(String::from("`.reins.toml` `[l3]` must be a TOML table"));
    };
    let mut cfg = L3Config::default();
    for (k, v) in tbl {
        match k.as_str() {
            "require_pub_fn_specs" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].require_pub_fn_specs` must be a boolean",
                    ));
                };
                cfg.require_pub_fn_specs = b;
            }
            "min_verified_coverage" => cfg.min_verified_coverage = parse_percentage("l3", k, v)?,
            "forbid_trusted_in_non_spec" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].forbid_trusted_in_non_spec` must be a boolean",
                    ));
                };
                cfg.forbid_trusted_in_non_spec = b;
            }
            "check_api_safety" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].check_api_safety` must be a boolean",
                    ));
                };
                cfg.check_api_safety = b;
            }
            "allow_proved_indexing_arithmetic" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].allow_proved_indexing_arithmetic` must be a boolean",
                    ));
                };
                cfg.allow_proved_indexing_arithmetic = b;
            }
            "allow_proved_unsafe" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].allow_proved_unsafe` must be a boolean",
                    ));
                };
                cfg.allow_proved_unsafe = b;
            }
            "also_require_kani" => {
                let Some(b) = v.as_bool() else {
                    return Err(String::from(
                        "`.reins.toml` `[l3].also_require_kani` must be a boolean",
                    ));
                };
                cfg.also_require_kani = b;
            }
            unknown => {
                return Err(format!(
                    "Unknown key `{unknown}` in `.reins.toml` `[l3]` (fail-closed). \
                     Supported keys: `require_pub_fn_specs`, `min_verified_coverage`, \
                     `forbid_trusted_in_non_spec`, `check_api_safety`, \
                     `allow_proved_indexing_arithmetic`, `allow_proved_unsafe`, `also_require_kani`."
                ));
            }
        }
    }
    Ok(cfg)
}

fn parse_non_empty_string_array(key: &str, value: &TomlValue) -> Result<Vec<String>, String> {
    let Some(arr) = value.as_array() else {
        return Err(format!(
            "`.reins.toml` key `{key}` must be an array of strings"
        ));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err(format!(
                "`.reins.toml` key `{key}` must contain only strings"
            ));
        };
        if s.trim().is_empty() {
            return Err(format!(
                "`.reins.toml` key `{key}` must not contain empty strings"
            ));
        }
        out.push(String::from(s));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn create_test_temp_dir(prefix: &str) -> PathBuf {
    let dir_name = format!("{prefix}-{}", std::process::id());
    let primary = env::temp_dir().join(&dir_name);
    if primary.exists() && fs::remove_dir_all(&primary).is_err() {
        // Best-effort cleanup before attempting creation.
    }
    match fs::create_dir_all(&primary) {
        Ok(()) => primary,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            // Fallback when the compiled binary inherits Windows Low Mandatory Integrity Level
            // from a sandboxed workspace directory and cannot write to Medium-IL `%TEMP%`.
            let fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target")
                .join("tmp")
                .join(&dir_name);
            if fallback.exists() {
                fs::remove_dir_all(&fallback).expect("cleanup fallback temp dir");
            }
            fs::create_dir_all(&fallback).expect("create fallback temp dir under target/tmp");
            fallback
        }
        Err(err) => panic!("create temp dir `{}`: {err}", primary.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_closed_on_malformed_or_unknown_reins_toml() {
        let tmp = create_test_temp_dir("reins-config-test");

        let ws = WorkspaceInfo {
            root: tmp.clone(),
            is_workspace: false,
            members: vec![MemberInfo {
                name: String::from("demo"),
                manifest_path: tmp.join("Cargo.toml"),
                rel_manifest_path: String::from("Cargo.toml"),
                member_rel_dir: String::new(),
                is_untested_proc_macro: false,
                depends_on_proved_ops: false,
                src_dirs: vec![String::from("src")],
                extra_rs_files: vec![],
            }],
        };

        // Unknown key must fail-closed.
        fs::write(tmp.join(".reins.toml"), "unknown_key = true\n").expect("write toml");
        let err = ReinsConfig::load(&ws).expect_err("unknown key must fail");
        assert!(err.contains("Unknown key"));

        // Unknown crate in [levels] must fail-closed.
        fs::write(tmp.join(".reins.toml"), "[levels]\nghost-crate = \"L2\"\n").expect("write");
        let err = ReinsConfig::load(&ws).expect_err("unknown crate must fail");
        assert!(err.contains("unknown workspace member"));

        // Invalid level must fail-closed.
        fs::write(tmp.join(".reins.toml"), "[levels]\ndemo = \"L9\"\n").expect("write");
        let err = ReinsConfig::load(&ws).expect_err("invalid level must fail");
        assert!(err.contains("Invalid assurance level"));

        // Out-of-range threshold must fail-closed.
        fs::write(tmp.join(".reins.toml"), "[l1]\nmin_line_coverage = 150.0\n").expect("write");
        let err = ReinsConfig::load(&ws).expect_err("out-of-range pct must fail");
        assert!(err.contains("between 0.0 and 100.0"));

        // Malformed multi-line array must fail-closed.
        fs::write(tmp.join(".reins.toml"), "scan_dirs = [\n  \"src\",\n").expect("write bad toml");
        let err = ReinsConfig::load(&ws).expect_err("malformed toml must fail");
        assert!(err.contains("Invalid TOML"));

        // Valid Phase 2/3 config parses cleanly and preserves mandatory paths.
        fs::write(
            tmp.join(".reins.toml"),
            "scan_dirs = [\n  \"src\",\n  \"tests\",\n]\n\
             protected_paths = [\n  \"docs/spec.md\",\n]\n\
             [levels]\ndemo = \"L3\"\n\
             [l1]\nmin_line_coverage = 88.5\nmin_region_coverage = 82\nmin_mutation_score = 85.0\n\
             [l2]\nrequire_pub_fn_contracts = true\nmin_contract_coverage = 100.0\n\
             [l3]\nrequire_pub_fn_specs = true\nmin_verified_coverage = 100.0\n\
             forbid_trusted_in_non_spec = true\ncheck_api_safety = true\n\
             allow_proved_indexing_arithmetic = true\nallow_proved_unsafe = false\n\
             also_require_kani = false\n",
        )
        .expect("write valid multi-line toml");
        let cfg = ReinsConfig::load(&ws).expect("valid Phase 3 toml should parse");
        assert_eq!(cfg.scan_dirs, vec!["src", "tests"]);
        assert_eq!(cfg.level_for("demo"), AssuranceLevel::L3);
        assert_eq!(cfg.level_for("unlisted"), AssuranceLevel::L0);
        assert!(cfg.l1.min_line_coverage > 88.0 && cfg.l1.min_line_coverage < 89.0);
        assert!(cfg.l1.min_region_coverage > 81.5 && cfg.l1.min_region_coverage < 82.5);
        assert!(cfg.l2.require_pub_fn_contracts);
        assert!(cfg.l3.require_pub_fn_specs);
        assert!(cfg.l3.allow_proved_indexing_arithmetic);
        assert!(!cfg.l3.allow_proved_unsafe);
        assert!(!cfg.l3.also_require_kani);
        assert!(cfg.crates_for_l2_kani(&ws).is_empty());
        assert_eq!(cfg.crates_for_l3_verus(&ws).len(), 1);
        assert!(cfg.is_protected_path("docs/spec.md"));
        assert!(cfg.is_protected_path("Cargo.toml"));
        assert!(cfg.is_protected_path("clippy.toml"));
        assert!(cfg.is_protected_path("mutants.toml"));
        assert!(cfg.is_protected_path("reins.lock"));
        assert!(cfg.is_protected_path("crates/foo/build.rs"));
        assert!(cfg.is_protected_path("crates/foo/src/spec_bar.rs"));

        fs::remove_dir_all(&tmp).expect("remove temp dir");
    }
}
