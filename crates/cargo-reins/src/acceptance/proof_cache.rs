//! Explicit, owner-pinned proof receipts. Never cache ordinary gates or deliveries.
use super::{Fields, hash};
use crate::Options;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const MATCH: &[&str] = &[
    "schema",
    "version",
    "tool_sha256",
    "input",
    "packages",
    "excluded",
    "plan",
    "host",
    "execution",
    "tools",
    "features",
    "build_env_sha256",
    "profile",
    "baseline",
    "baseline_path",
    "workspace",
    "resolution",
];

fn compatible(old: &Value, now: &Value) -> bool {
    old.field("status") == "passed"
        && old.field("delivery_status") == "completed"
        && now.field("resolution").is_string()
        && MATCH.iter().all(|k| old.field(k) == now.field(k))
}

// Bind feature resolution and reject mutable dependencies outside the snapshot.
pub(super) fn resolution(root: &Path, files: &super::Inputs) -> Option<String> {
    let output = crate::config::cargo_command(root)
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).ok()?;
    for pkg in metadata.field("packages").as_array()? {
        if pkg.field("source").is_null() {
            let manifest = Path::new(pkg.field("manifest_path").as_str()?);
            let name = manifest
                .strip_prefix(root)
                .ok()?
                .to_str()?
                .replace('\\', "/");
            if !files.contains_key(&name) {
                return None;
            }
        }
    }
    let bytes = serde_json::to_vec(metadata.get("resolve")?).ok()?;
    Some(format!("{:x}", Sha256::digest(bytes)))
}

pub(super) fn load(
    root: &Path,
    opts: &Options,
    report: &mut Value,
) -> Result<Option<Value>, String> {
    let (Some(path), Some(pin)) = (&opts.reuse_proof, &opts.proof_sha256) else {
        return Ok(None);
    };
    let path = path
        .canonicalize()
        .map_err(|e| format!("incomplete trusted receipt: {e}"))?;
    if path.starts_with(root.canonicalize().map_err(super::err)?) {
        return Err("incomplete Proof source must be outside workspace".into());
    }
    let bytes = fs::read(&path).map_err(super::err)?;
    if *pin != format!("{:x}", Sha256::digest(&bytes)) {
        return Err("incomplete Trusted proof digest mismatch".into());
    }
    let old: Value = serde_json::from_slice(&bytes).map_err(super::err)?;
    // Restrict reads to a prior immutable run in the operator's external store.
    // A renamed JSON export, latest.json or a path copied from a project is not a source.
    let store = std::env::var_os("REINS_RECEIPTS")
        .ok_or("incomplete Set REINS_RECEIPTS to the trusted external store")?;
    let store = Path::new(&store)
        .canonicalize()
        .map_err(super::err)?
        .join(format!(
            "{:x}",
            Sha256::digest(root.to_string_lossy().as_bytes())
        ));
    let run = path
        .parent()
        .ok_or("incomplete Missing receipt directory")?;
    if run.parent() != Some(store.as_path())
        || path != run.join("report.json")
        || run
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.parse::<u128>().is_err())
        || old.field("directory").as_str().map(Path::new) != Some(run)
    {
        return Err("incomplete Expected original external run directory and report.json".into());
    }
    if !compatible(&old, report) {
        *report.slot("proof_cache")? =
            json!("miss: changed inputs or unavailable dependency resolution; fresh run");
        return Ok(None);
    }
    *report.slot("proof_cache")? = json!({"source":path,"sha256":pin,"reused":[]});
    Ok(Some(old))
}

pub(super) fn reuse(
    old: &Value,
    gate: &str,
    dir: &Path,
    report: &mut Value,
) -> Result<bool, String> {
    if !matches!(gate, "verus" | "kani") {
        return Ok(false);
    }
    let Some(row) = old.field("steps").as_array().and_then(|steps| {
        steps.iter().find(|s| {
            s.field("name") == gate
                && s.field("status") == "passed"
                && s.field("exit") == 0
                && s.field("proof_count").as_u64().is_some_and(|n| n > 0)
                && s.field("reused_from").is_null()
        })
    }) else {
        return Ok(false);
    };
    let Some(path) = row.field("log").as_str() else {
        return Ok(false);
    };
    let Some(source) = old.field("directory").as_str() else {
        return Ok(false);
    };
    if Path::new(path) != Path::new(source).join(format!("{gate}.log"))
        || Path::new(path).is_symlink()
    {
        return Ok(false);
    }
    let dest = dir.join(format!("{gate}.log"));
    if fs::copy(path, &dest).is_err() || *row.field("log_sha256") != hash(&dest)? {
        return Ok(false);
    }
    let mut current = row.clone();
    *current.slot("log")? = json!(dest);
    *current.slot("reused_from")? = report.field("proof_cache").field("sha256").clone();
    report
        .slot("steps")?
        .as_array_mut()
        .ok_or("missing steps")?
        .push(current);
    report
        .slot("proof_cache")?
        .slot("reused")?
        .as_array_mut()
        .ok_or("missing cache list")?
        .push(json!(gate));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_proof_input_must_match() {
        let source =
            json!({"status":"passed","delivery_status":"completed","resolution":"features"});
        assert!(compatible(&source, &source));
        for key in MATCH {
            let mut changed = source.clone();
            *changed.slot(key).expect("object") = json!("different");
            assert!(!compatible(&source, &changed), "{key}");
        }
    }
}
