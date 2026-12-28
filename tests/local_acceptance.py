"""Exercise the installed-style CLI against disposable, offline Rust repositories."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

cli = Path(sys.argv[1]).resolve(strict=True)
env = os.environ.copy()
env.pop("CARGO_TARGET_DIR", None)
env.update(CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS="2")


def command(root, *args, code=0):
    result = subprocess.run(args, cwd=root, env=env, capture_output=True, encoding="utf-8",
                            errors="replace", timeout=150)
    if result.returncode != code:
        raise AssertionError((args, result.returncode, result.stdout, result.stderr))
    return result.stdout


def write(root, path, value):
    file = root / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(value, encoding="utf-8")


def commit(root):
    command(root, "git", "add", ".")
    command(root, "git", "-c", "user.name=Test", "-c", "user.email=test@localhost",
            "commit", "-qm", "Fixture baseline")



CASE = '[[case]]\nid="number"\nrequirement="exact digits"\nbin="exporter"\nargs=[]\nstdout="123\\n"\n'

def review_requirements(root):
    spec = CASE + """
[[requirement]]
id="DEC"
title="Number export"
inputs="integer"
errors="reject invalid"
tolerance="byte exact"
resources="one line"
performance="not measured"
cases=["number"]
[requirement.zh]
title="整数输出"
inputs="整数"
errors="拒绝无效输入"
tolerance="逐字节一致"
resources="一行"
performance="未测速"
[[counterexample]]
id="extra-zero"
case="number"
stdout="0123"
"""
    write(root, "reins-acceptance.toml", spec)
    assert "Number export" in command(root, cli, "spec")
    assert "整数输出" in command(root, cli, "spec", "--lang", "zh")
    assert "整数输出" not in command(root, cli, "spec", "--json")
    proposal = root.parent / "proposal.toml"
    write(root, proposal, spec.replace("byte exact", "error <= 0.01"))
    data = json.loads(command(root, cli, "spec", "--proposal", proposal, "--json"))
    assert data["changes"][0]["impact"] == "output_equivalence_changed"
    write(root, proposal, spec.replace('stdout="0123"', 'stderr="unchecked"'))
    missed = json.loads(command(root, cli, "spec", "--proposal", proposal, "--json", code=1))
    assert not missed["counterexamples"][0]["rejected"]
    assert missed["counterexamples"][0]["requirements"] == ["DEC"]
    assert (root / "reins-acceptance.toml").read_text(encoding="utf-8") == spec
    command(root, cli, "spec", "--lang", "invalid", code=1)


def module_review(root):
    write(root, "Cargo.toml", '[workspace]\nresolver="2"\nmembers=["geometry","ui"]\n')
    for pkg in ("geometry", "ui"):
        write(root, pkg + "/Cargo.toml", f'[package]\nname="{pkg}"\nversion="0.1.0"\nedition="2021"\n')
    with (root / "ui/Cargo.toml").open("a", encoding="utf-8") as f:
        f.write('[dependencies]\ngeometry={path="../geometry"}\n')
    write(root, "geometry/src/lib.rs", "pub mod export;")
    path = "geometry/src/export/mod.rs"
    write(root, path, "pub fn value()->u32{42}\n#[test] fn exports(){assert_eq!(value(),42);}")
    write(root, "ui/src/lib.rs", "#[test] fn uses_api(){let n=geometry::export::value();assert_eq!(n,42);}")
    preview = json.loads(command(root, cli, "init", "--module", "geometry/src/export", "--dry-run", "--json"))
    assert preview["files"] == [path]
    assert any(m["package"] == "ui" for m in preview["caller_candidates"])
    assert not (root / ".reins.toml").exists()
    args = [cli, "inspect", "--module", path, "--caller", "ui", "--json"]
    result = json.loads(command(root, *args, "--test-filter", "exports"))
    assert [s["passed"] for s in result["tests"]] == [1, 1]
    command(root, *args, "--test-filter", "absent", code=1)
    write(root, path, "pub fn value()->u32{43}")
    failed = json.loads(command(root, *args, code=1))
    assert "uses_api" in str(failed["errors"])
    print("PASS module preview, filtered tests and caller regression")


def fixture(root, scoped):
    command(root, "git", "init", "-q")
    write(root, ".gitignore", "/target\n")
    manifest = '[package]\nname="exporter"\nversion="0.1.0"\nedition="2021"\n'
    program = 'fn main() {\n    println!("123");\n}\n'
    if scoped:
        write(root, "Cargo.toml", '[workspace]\nresolver="2"\nmembers=["exporter","geometry","ui"]\n')
        for name in ["exporter", "geometry", "ui"]:
            write(root, name + "/Cargo.toml", manifest.replace("exporter", name))
        write(root, "exporter/src/main.rs", program)
        write(root, "geometry/src/lib.rs", "pub fn value() -> u32 {\n    1\n}\n")
        write(root, "ui/src/main.rs", "fn main( ) { println!(\"legacy\"); }")
        source = "exporter/src/main.rs"
        init = ["init", "-p", "exporter", "-p", "geometry"]
    else:
        write(root, "Cargo.toml", manifest)
        source = "src/main.rs"
        write(root, source, program)
        init = ["init"]
    preview=json.loads(command(root, cli, "init", "--module", source, "--dry-run", "--json"))
    assert preview["owner"] == "exporter" and source in preview["files"]
    assert not preview["formal_acceptance"] and not preview["tests"]
    command(root, cli, "inspect", "--module", source)
    command(root, cli, "init", "-p", "missing", "--dry-run", code=1)
    command(root, cli, *init, "--dry-run")
    assert not (root / ".reins.toml").exists()
    command(root, cli, *init, *(["--lang", "zh"] if scoped else []))
    for target in ["AGENTS.md", "CLAUDE.md", "skills/rust-rattle-reins/SKILL.md",
                   "skills/rust-rattle-reins/references/acceptance.md",
                   "skills/rust-rattle-reins/references/performance.md"]:
        assert (root / target).is_file(), target
    assert not list(root.rglob("*.zh-CN.md")), "Agent instructions must be English only"
    write(root, "reins-acceptance.toml", CASE)
    if not scoped:
        review_requirements(root)
    command(root, cli, "lock")
    commit(root)
    base = root.parent / "baseline"
    base.write_bytes((root / "reins.lock").read_bytes())
    report = json.loads(command(root, cli, "verify", "--baseline", base, "--json"))
    if not scoped:
        assert report["requirements"][0]["evidence"][0]["kind"] == "example"
        assert "整数输出" in command(root, cli, "report", "--lang", "zh")
        assert "整数输出" not in command(root, cli, "report")
        assert report["counterexamples"][0]["rejected"]
    assert report["baseline"] == "external lock"
    command(root, cli, "report")
    base.write_text("changed")
    command(root, cli, "report", code=2)
    command(root, cli, "verify", "--baseline", base, "--json", code=1)
    assert report["status"] == "passed" and len(report["cases"]) == 1
    assert report["excluded"] == (["ui"] if scoped else [])
    assert report["plan"] == ["check", "release-check"]
    if scoped:
        assert "lints" not in (root / "ui/Cargo.toml").read_text()
        command(root, cli, "verify", "-p", "ui", code=1)
    else:
        report = json.loads(command(root, cli, "verify", "--json"))
        original_flags = env.get("RUSTFLAGS")
        env["RUSTFLAGS"] = "-C opt-level=1"
        command(root, cli, "report", code=2)
        if original_flags is None:
            del env["RUSTFLAGS"]
        else:
            env["RUSTFLAGS"] = original_flags
        command(root, cli, "report")
        artifact = Path(report["artifacts"]["exporter"]["path"])
        artifact.write_bytes(b"changed")
        command(root, cli, "report", code=2)
    write(root, source, program.replace("123", "124"))
    failed = json.loads(command(root, cli, "verify", "--json", code=1))
    assert "number" in failed["reason"]
    again = json.loads(command(root, cli, "report", "--json", code=1))
    assert again["last_success"] == report["directory"]
    write(root, source, program)
    command(root, cli, "report", code=2)
    if not scoped:
        spec = CASE
        write(root, "reins-acceptance.toml", spec + 'file_before="keep"\nfile_after="changed"\n')
        command(root, cli, "lock")
        commit(root)
        failed = json.loads(command(root, cli, "verify", "--json", code=1))
        assert "file match false" in failed["reason"]
        write(root, "reins-acceptance.toml", spec + "timeout_seconds=1\n")
        command(root, cli, "lock")
        commit(root)
        write(root, source, "fn main() {\n    std::thread::sleep(std::time::Duration::from_secs(5));\n}\n")
        deadline = json.loads(command(root, cli, "verify", "--json", code=2))
        assert "deadline exceeded" in deadline["reason"]
        write(root, source, program)
    if not scoped:
        write(root, "reins-acceptance.toml", (root / "reins-acceptance.toml").read_text(encoding="utf-8")
              + '\n[[hotspot]]\nbin="exporter"\nsymbol="definitely_absent"\n')
        command(root, cli, "lock")
        commit(root)
        missing = json.loads(command(root, cli, "verify", "--json", code=2))
        assert missing["status"] == "incomplete" and "codegen" in missing["reason"]
    print("PASS", "selected packages" if scoped else "whole project", "release, rejection, stale report")


with tempfile.TemporaryDirectory(prefix="reins-cli-") as temp:
    module_review(Path(temp) / "modules")
    for scoped in (False, True):
        root = Path(temp) / str(scoped)
        root.mkdir()
        fixture(root, scoped)
