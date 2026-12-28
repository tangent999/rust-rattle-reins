"""Exercise packaged commands on disposable plans and an offline Rust project."""
from pathlib import Path
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile

cli = Path(sys.argv[1]).resolve(strict=True)
src = Path(__file__).resolve().parents[1] / "crates/cargo-reins/src"
env = dict(os.environ, CARGO_NET_OFFLINE="true", PYTHONDONTWRITEBYTECODE="1")
for key in ("CARGO_TARGET_DIR", "REINS_RECEIPTS"):
    env.pop(key, None)


def run(*args, cwd=None, code=0):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, timeout=150)
    assert result.returncode == code, (args, result.returncode, result.stdout[-1800:], result.stderr[-1800:])
    return result.stdout


def module(name):
    spec = importlib.util.spec_from_file_location(name, src / (name + ".py"))
    obj = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(obj)
    return obj


def disassembly():
    inspect = module("codegen").inspect_text
    for fmt, call, ret in [("elf64-x86-64", "callq", "retq"), ("elf64-littleaarch64", "bl", "ret")]:
        start = f"file format {fmt}\n0000 <hot>:\n"
        clean = start + f"0: {ret}\n"
        assert inspect(clean, "hot")["result"] == "no_direct_reference"
        assert inspect(clean + clean, "hot")["result"] == "unknown"
        assert inspect(clean, "missing")["result"] == "unknown"
        assert inspect(start + f"0: {call} 0x1000\n", "hot")["result"] == "unknown"
        assert inspect(start + "0: <unknown>\n1: ret\n", "hot")["result"] == "unknown"
        for name, marker in [("bounds", "panic_bounds_check"), ("overflow", "panic_const_add_overflow"),
                             ("allocation", "__rust_alloc"), ("reallocation", "__rust_realloc")]:
            assert inspect(start + f"0: {call} 0x1000 <{marker}>\n", "hot")["checks"][name] == "found"
    print("PASS direct references, unresolved transfers, unknown, missing & ambiguous symbols")


def screen(folder):
    plan = folder / "plan.toml"
    for name in ["in", "expected"]:
        (folder / name).write_bytes(b"abc")
    python = json.dumps(sys.executable)
    config = f'''
input="in"
expected="expected"
rounds=3
warmup=0
strategies=["reuse"]
max_candidates=2
threads=1
[[candidate]]
name="base"
program={python}
args=["-c","import sys,time;time.sleep(.04);sys.stdout.buffer.write(sys.stdin.buffer.read())"]
[[candidate]]
name="bad"
strategy="reuse"
program={python}
args=["-c","print(3)"]
[[candidate]]
name="ok"
strategy="reuse"
program={python}
args=["-c","import sys;sys.stdout.buffer.write(sys.stdin.buffer.read())"]
[[candidate]]
name="skip"
program="never-start"
strategy="reuse"
'''
    plan.write_text(config)
    pin = json.loads(run(cli, "bench", plan, "--seal"))["pin"]
    out = folder / "run.json"
    r = json.loads(run(cli, "bench", plan, "--pin", pin, "--out", out))
    assert r["untried"] == ["skip"] and r["stop"] == "candidate_limit"
    assert r["results"][1]["error"] and not r["results"][2]["error"]
    assert len(r["results"][2]["samples_ns"]) == 3 and r["results"][2]["max_kib"]
    assert json.loads(run(cli, "compare", out))["best"] == r["best"]
    run(cli, "bench", plan, "--out", out, code=2)
    for change in ('threads=2', 'strategy="parallel"'):
        plan.write_text(config.replace('strategy="reuse"', change, 1))
        run(cli, "bench", plan, "--seal", code=2)
    plan.write_text("seconds=0.1\n" + config.replace(".04", "3"))
    timed = json.loads(run(cli, "bench", plan, "--out", folder/"timed.json", code=2))
    assert timed["stop"] == "budget"
    plan.write_text(config)
    (folder / "in").write_bytes(b"changed")
    run(cli, "bench", plan, "--pin", pin, "--out", folder/"stale.json", code=2)
    assess = module("measure").assess
    base = dict(median_ns=100, mad_ns=2, max_kib=100)
    assert assess(base, dict(base, median_ns=50, max_kib=111), 5, 10) == "over_memory_limit"
    assert assess(base, dict(base, median_ns=98), 1, 10) == "uncertain"
    print("PASS pin, policy, budget, peak memory, exact output, comparison & noise")


def explore(folder):
    root = folder / "workspace"
    root.mkdir()
    run("git", "init", "-q", cwd=root)
    (root / ".gitignore").write_text("/target\n")
    (root / "Cargo.toml").write_text('[package]\nname="echo_sample"\nversion="0.1.0"\nedition="2021"\n')
    (root / "src").mkdir()
    (root / "src/main.rs").write_text(
        "fn main() -> std::io::Result<()> {\n"
        "    std::io::copy(&mut std::io::stdin(), &mut std::io::stdout())?;\n"
        "    Ok(())\n}\n")
    run(cli, "init", cwd=root)
    run(cli, "lock", cwd=root)
    run("git", "add", ".", cwd=root)
    run("git", "-c", "user.name=Test", "-c", "user.email=test@localhost", "commit", "-qm", "fixture", cwd=root)
    base = run("git", "rev-parse", "HEAD", cwd=root).decode().strip()
    shutil.copyfile(root / "reins.lock", folder / "approved")
    run("cargo", "build", "--release", "--locked", cwd=root)
    binary = root / "target/release" / ("echo_sample.exe" if os.name == "nt" else "echo_sample")
    shutil.copy2(binary, folder / binary.name)
    (folder / "input").write_bytes(b"123")
    (folder / "unseen").write_bytes(b"unexpected\n")
    plan = folder / "trusted.toml"
    config = f'''
input="input"
expected="input"
baseline="approved"
build="cargo build --release --locked"
modules=["src"]
base_commit="{base}"
rounds=3
warmup=0
[[workload]]
name="holdout"
input="unseen"
expected="unseen"
[[candidate]]
name="baseline"
program={json.dumps(sys.executable)}
args=["-c","import sys,time;time.sleep(.04);sys.stdout.buffer.write(sys.stdin.buffer.read())"]
[[candidate]]
name="new"
program="{binary.name}"
workspace="workspace"
bin="echo_sample"
'''
    plan.write_text(config)
    pin = json.loads(run(cli, "explore", plan, "--seal"))["pin"]
    report = json.loads(run(cli, "explore", plan, "--pin", pin, "--out", folder/"candidate.json"))
    assert report["decision"] == "verified_candidate", report
    assert report["delivery"]["sha256"] == report["results"][1]["sha256"]
    (root / "unapproved").write_bytes(b"unexpected")
    run(cli, "explore", plan, "--seal", code=2)
    print("PASS module boundary, held-out output, independent verify and exact artifact match")


disassembly()
with tempfile.TemporaryDirectory(prefix="reins-perf-") as tmp:
    folder = Path(tmp)
    result = json.loads(run(cli, "setup", "--level", "L0", cwd=folder))
    assert not result["applied"] and not result["compatibility"]["native"]
    assert "kani-verifier" not in str(result["commands"])
    screen(folder)
    explore(folder)
