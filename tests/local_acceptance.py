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
    command(root, cli, "init", "--module", source, "--dry-run")
    command(root, cli, "inspect", "--module", source)
    command(root, cli, "init", "-p", "missing", "--dry-run", code=1)
    command(root, cli, *init, "--dry-run")
    assert not (root / ".reins.toml").exists()
    command(root, cli, *init)
    write(root, "reins-acceptance.toml",
          '[[case]]\nid="number"\nrequirement="exact digits"\nbin="exporter"\nargs=[]\nstdout="123\\n"\n')
    command(root, cli, "lock")
    commit(root)
    base = root.parent / "baseline"
    base.write_bytes((root / "reins.lock").read_bytes())
    report = json.loads(command(root, cli, "verify", "--baseline", base, "--json"))
    assert report["baseline"] == "external lock"
    command(root, cli, "report")
    base.write_text("changed")
    command(root, cli, "report", code=2)
    command(root, cli, "verify", "--baseline", base, "--json", code=1)
    assert report["status"] == "通过" and len(report["cases"]) == 1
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
        spec = (root / "reins-acceptance.toml").read_text(encoding="utf-8")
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
        assert missing["status"] == "未完成" and "codegen" in missing["reason"]
    print("PASS", "selected packages" if scoped else "whole project", "release, rejection, stale report")


with tempfile.TemporaryDirectory(prefix="reins-cli-") as temp:
    for scoped in (False, True):
        root = Path(temp) / str(scoped)
        root.mkdir()
        fixture(root, scoped)
