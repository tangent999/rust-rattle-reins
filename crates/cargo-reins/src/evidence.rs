//! Executable acceptance examples for the delivered binaries.
use serde_json::{Value, json};
use std::io::{self, Read};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};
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
    if doc.keys().any(|k| k != "case" && k != "hotspot") {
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
                "id" | "requirement"
                    | "bin"
                    | "args"
                    | "stdout"
                    | "exit"
                    | "stderr"
                    | "timeout_seconds"
                    | "file_before"
                    | "file_after"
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
        if req.trim().is_empty() {
            return Err(format!("case {id} lacks requirement"));
        }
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
        // The verifier only writes a fixed fixture name inside a new per-case directory.
        let fixture = work.join("output.txt");
        if t.contains_key("file_before") {
            if !t.contains_key("file_after") {
                return Err(format!("case {id}: file_before requires file_after"));
            }
            fs::write(&fixture, field("file_before")?).map_err(|e| e.to_string())?;
        }
        let seconds = match t.get("timeout_seconds") {
            None => 30,
            Some(v) => v
                .as_integer()
                .and_then(|s| u64::try_from(s).ok())
                .filter(|s| *s > 0)
                .ok_or("timeout_seconds must be positive")?,
        };
        let result = run_case(path, &args, &work, Duration::from_secs(seconds))
            .map_err(|e| format!("未完成 case {id}: {e}"))?;
        let stdout =
            matches_file(&work.join("stdout"), expected.as_bytes()).map_err(|e| e.to_string())?;
        let stderr = !t.contains_key("stderr")
            || matches_file(&work.join("stderr"), field("stderr")?.as_bytes())
                .map_err(|e| e.to_string())?;
        let check_file = t.contains_key("file_after");
        let output_file = !check_file
            || (fixture.is_file()
                && !fixture.is_symlink()
                && matches_file(&fixture, field("file_after")?.as_bytes())
                    .map_err(|e| format!("未完成 case {id}: {e}"))?);
        if result.code().map(i64::from) != Some(exit) || !stdout || !stderr || !output_file {
            return Err(format!(
                "Case {id} failed: {req} ({} actual exit {result}, stdout match {stdout}, stderr match {stderr}, file match {output_file})",
                work.display()
            ));
        }
        evidence.push(json!({"id":id,"requirement":req,"binary":bin,"kind":"example","exit":exit,"work":work,"checked_file":check_file}));
    }
    if let Some(list) = doc.get("hotspot") {
        for item in list.as_array().ok_or("Expected [[hotspot]]")? {
            let t = item.as_table().ok_or("Expected [[hotspot]]")?;
            if t.len() != 2 {
                return Err("Expected exactly hotspot.bin and hotspot.symbol".into());
            }
            let bin = t
                .get("bin")
                .and_then(toml::Value::as_str)
                .ok_or("Expected hotspot.bin")?;
            let symbol = t
                .get("symbol")
                .and_then(toml::Value::as_str)
                .ok_or("Expected hotspot.symbol")?;
            let path = artifacts
                .get(bin)
                .and_then(|v| v.get("path"))
                .and_then(Value::as_str)
                .ok_or("Unknown hotspot binary")?;
            let out = python()
                .args(["codegen", path, symbol, "--require-no-direct-bounds"])
                .output()
                .map_err(|e| format!("未完成 codegen: {e}"))?;
            if !out.status.success() {
                let reason = if out.status.code() == Some(1) {
                    "不通过"
                } else {
                    "未完成"
                };
                return Err(format!(
                    "{reason} codegen {symbol}: {} {}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            evidence.push(
                serde_json::from_slice(&out.stdout).map_err(|e| format!("未完成 codegen: {e}"))?,
            );
        }
    }
    Ok(json!(evidence))
}

pub(crate) fn python() -> Command {
    let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
    cmd.args(["-I", "-c", include_str!("measure.py")]);
    cmd
}

// Keep untrusted output out of the supervisor's memory. The files remain as evidence.
fn run_case(path: &str, args: &[&str], work: &Path, limit: Duration) -> io::Result<ExitStatus> {
    let start = Instant::now();
    let mut child = Command::new(path)
        .args(args)
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(fs::File::create(work.join("stdout"))?)
        .stderr(fs::File::create(work.join("stderr"))?)
        .spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= limit {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "case deadline exceeded",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn matches_file(path: &Path, expected: &[u8]) -> io::Result<bool> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(
        u64::try_from(expected.len())
            .unwrap_or(u64::MAX)
            .saturating_add(1),
    )
    .read_to_end(&mut bytes)?;
    Ok(bytes == expected)
}
