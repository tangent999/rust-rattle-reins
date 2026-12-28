"""Exercise the Linux Cargo runner in an isolated workspace with the real cargo-mutants."""
from pathlib import Path
import os
import sys
import subprocess
import tempfile
import json

cli = Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory(prefix="reins-limit-") as t:
    root = Path(t)
    (root / 'Cargo.toml').write_text('[package]\nname="limits"\nversion="0.1.0"\nedition="2021"\n')
    (root / 'src').mkdir()
    (root / 'src/lib.rs').write_text("""
pub fn works() -> bool {
    true
}

#[test]
fn finite_test_limit() {
    if !works() {
        let limits = std::fs::read_to_string("/proc/self/limits").expect("limits");
        let line = limits.lines().find(|s| s.starts_with("Max address space")).expect("limit");
        let cap: u64 = line.split_whitespace().nth(3).expect("limit").parse().expect("finite limit");
        assert!((512_u64 << 20..=2048_u64 << 20).contains(&cap));
        // Reserve without touching the pages. The kernel must reject this request.
        let capacity = usize::try_from(cap).expect("address size");
        let data = Vec::<u8>::with_capacity(capacity);
        assert_ne!(data.capacity(), capacity, "the requested allocation should have failed");
    }
}
""")
    env = os.environ.copy()
    env.pop("CARGO_TARGET_DIR", None)
    env["CARGO_NET_OFFLINE"] = "true"

    def run(*args, expected=0):
        result = subprocess.run(args, cwd=root, env=env, capture_output=True, text=True, timeout=150)
        assert result.returncode == expected, (result.stdout, result.stderr)
        return result

    run("git", "init", "-q")
    (root / ".gitignore").write_text("/target\n")
    run("cargo", "fmt")
    run(cli, "init")
    run(cli, "lock")
    run("git", "add", ".")
    run("git", "-c", "user.name=Test", "-c", "user.email=test@localhost", "commit", "-qm", "Fixture")
    verification = run(cli, "verify", "--mutants", "--json", expected=2)
    report = json.loads(verification.stdout)
    assert report["status"] == "incomplete" and report["mutation_issue"] == "allocation_failure", report
    step = report["steps"][-1]
    assert step["name"] == "mutants" and step["status"] == "incomplete"
    log = Path(step["log"]).read_text()
    assert "allocation_failures=1" in log and "caught=0" in log, log
    assert not report["artifacts"] and report["delivery_status"] == "not_run"
    for lang, message in [("en", "Allocation failures"), ("zh", "内存分配失败")]:
        replay = run(cli, "report", "--lang", lang, expected=2)
        assert (replay.stdout + replay.stderr).count(message) == 1
    print("PASS allocation failure is isolated and receives no detection credit")

    # Leave the function deliberately under-specified. A completed low score
    # must remain a real failure with the log available for review.
    (root / "src/lib.rs").write_text("""
pub fn is_positive(value: i32) -> bool {
    value > 0
}

#[test]
fn finite_test_limit() {
    assert!(is_positive(5));
}
""")
    run("cargo", "fmt")
    failed = run(cli, "verify", "--mutants", "--json", expected=1)
    status = json.loads(failed.stdout)
    assert status["status"] == "failed" and status.get("mutation_issue") == "score_below_policy", status
    assert "MISSED" in Path(status["steps"][-1]["log"]).read_text()
    replay = run(cli, "report", expected=1)
    assert "MISSED" not in replay.stdout + replay.stderr
    print("PASS low mutation score remains a failure and details stay in the log")
