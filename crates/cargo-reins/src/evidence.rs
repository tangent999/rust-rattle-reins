//! Executable acceptance examples for the delivered binaries.
use serde_json::{Value, json};
use std::io::{self, Read};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};
use std::{fs, path::Path, process::Command};

pub(crate) fn cases(
    spec: &crate::specification::Spec,
    dir: &Path,
    artifacts: &Value,
    evidence: &mut Vec<Value>,
) -> Result<(), String> {
    for (i, c) in spec.case.iter().enumerate() {
        let id = &c.id;
        let path = artifacts
            .get(&c.bin)
            .and_then(|v| v.get("path"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("case {id}: unknown binary {}", c.bin))?;
        let work = dir.join(format!("case-{i}"));
        fs::create_dir(&work).map_err(|e| e.to_string())?;
        let fixture = work.join("output.txt");
        if let Some(before) = &c.file_before {
            fs::write(&fixture, before).map_err(|e| e.to_string())?;
        }
        let start = Instant::now();
        let result = run_case(
            path,
            &c.args,
            &work,
            Duration::from_secs(c.timeout_seconds.unwrap_or(30)),
        )
        .map_err(|e| format!("incomplete case {id}: {e}"))?;
        let elapsed = start.elapsed();
        let check = |p: &Path, text: &str| {
            matches_file(p, text.as_bytes()).map_err(|e| format!("incomplete case {id}: {e}"))
        };
        let stdout = check(&work.join("stdout"), &c.stdout)?;
        let stderr = match &c.stderr {
            Some(text) => check(&work.join("stderr"), text)?,
            None => true,
        };
        let output_file = match &c.file_after {
            Some(text) => fixture.is_file() && !fixture.is_symlink() && check(&fixture, text)?,
            None => true,
        };
        if result.code() != Some(c.exit) || !stdout || !stderr || !output_file {
            return Err(format!(
                "Case {id} failed: {} ({} actual exit {result}, stdout match {stdout}, stderr match {stderr}, file match {output_file})",
                c.requirement,
                work.display()
            ));
        }
        if let Some(ms) = c.max_ms
            && elapsed > Duration::from_millis(ms)
        {
            return Err(format!("Case {id} failed: {elapsed:?} exceeded {ms} ms"));
        }
        evidence.push(json!({"id":id,"requirement":c.requirement,"binary":c.bin,"kind":"example","exit":c.exit,"work":work,"checked_file":c.file_after.is_some(),"max_ms":c.max_ms,"elapsed_us":elapsed.as_micros()}));
    }
    for item in &spec.hotspot {
        let bin = &item.bin;
        let symbol = &item.symbol;
        let path = artifacts
            .get(bin)
            .and_then(|v| v.get("path"))
            .and_then(Value::as_str)
            .ok_or("Unknown hotspot binary")?;
        let mut cmd = python("codegen");
        cmd.args(["codegen", path, symbol, "--require-no-direct-bounds"]);
        for requirement in &item.forbid {
            cmd.arg("--forbid").arg(requirement);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("incomplete codegen: {e}"))?;
        let observed: Value = serde_json::from_slice(&out.stdout).map_err(|e| {
            format!(
                "incomplete codegen: {e} {}",
                String::from_utf8_lossy(&out.stderr)
            )
        })?;
        evidence.push(observed.clone());
        if !out.status.success() {
            let reason = if out.status.code() == Some(1) {
                "failed"
            } else {
                "incomplete"
            };
            return Err(format!(
                "{reason} codegen {symbol}: {} {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        if observed.get("sha256") != artifacts.get(bin).and_then(|a| a.get("sha256"))
            || item.forbid.iter().any(|name| {
                observed
                    .get("checks")
                    .and_then(|v| v.get(name))
                    .and_then(Value::as_str)
                    != Some("no_direct_reference")
            })
            || observed.get("result").and_then(Value::as_str) != Some("no_direct_reference")
        {
            return Err(format!(
                "incomplete codegen: missing or mismatched observation for {symbol}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn python(action: &str) -> Command {
    let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
    let script = match action {
        "codegen" => include_str!("codegen.py"),
        "setup" => include_str!("setup.py"),
        _ => include_str!("measure.py"),
    };
    cmd.args(["-I", "-c", script]);
    cmd
}

// Keep untrusted output out of the supervisor's memory. The files remain as evidence.
fn run_case(path: &str, args: &[String], work: &Path, limit: Duration) -> io::Result<ExitStatus> {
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
