//! Executable acceptance examples for the delivered binaries.
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

pub(crate) fn cases(root: &Path, dir: &Path, artifacts: &Value) -> Result<Value, String> {
    let path = root.join("reins-acceptance.toml");
    if !path.exists() {
        return Ok(json!([]));
    }
    let doc = fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .parse::<toml::Table>()
        .map_err(|e| e.to_string())?;
    if doc.keys().any(|k| k != "case") {
        return Err("Unknown acceptance field".into());
    }
    let examples = doc
        .get("case")
        .and_then(toml::Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("Expected at least one [[case]]")?;
    let mut ids = BTreeSet::new();
    let mut evidence = Vec::new();
    for (i, example) in examples.iter().enumerate() {
        let t = example.as_table().ok_or("case must be a table")?;
        if t.keys().any(|k| {
            !matches!(
                k.as_str(),
                "id" | "requirement" | "bin" | "args" | "stdout" | "exit" | "stderr"
            )
        }) {
            return Err("Unknown field in acceptance case".into());
        }
        let field = |k: &str| {
            t.get(k)
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("case {i}: expected string {k}"))
        };
        let id = field("id")?;
        if id.trim().is_empty() || !ids.insert(id) {
            return Err(format!("Invalid/duplicate case ID: {id}"));
        }
        let req = field("requirement")?;
        let bin = field("bin")?;
        let path = artifacts
            .get(bin)
            .and_then(|v| v.get("path"))
            .unwrap_or(&Value::Null)
            .as_str()
            .ok_or_else(|| format!("case {id}: unknown binary {bin}"))?;
        let args = t
            .get("args")
            .and_then(toml::Value::as_array)
            .ok_or("case.args required")?
            .iter()
            .map(|v| v.as_str().ok_or("argument must be string"))
            .collect::<Result<Vec<_>, _>>()?;
        let expected = field("stdout")?;
        let exit = if t.contains_key("exit") {
            t["exit"].as_integer().ok_or("expected integer exit")?
        } else {
            0
        };
        let work = dir.join(format!("case-{i}"));
        fs::create_dir(&work).map_err(|e| e.to_string())?;
        let result = Command::new(path)
            .args(args)
            .current_dir(&work)
            .output()
            .map_err(|e| e.to_string())?;
        fs::write(work.join("stdout"), &result.stdout).map_err(|e| e.to_string())?;
        fs::write(work.join("stderr"), &result.stderr).map_err(|e| e.to_string())?;
        if result.status.code().map(i64::from) != Some(exit)
            || result.stdout != expected.as_bytes()
            || (t.contains_key("stderr") && result.stderr != field("stderr")?.as_bytes())
        {
            return Err(format!(
                "Case {id} failed: {req} ({} actual exit {})",
                work.display(),
                result.status
            ));
        }
        evidence.push(json!({"id":id,"requirement":req,"binary":bin,"kind":"example","exit":exit,"work":work}));
    }
    Ok(json!(evidence))
}
