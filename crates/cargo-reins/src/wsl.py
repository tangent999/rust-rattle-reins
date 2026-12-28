"""WSL-only helper. Copy the Windows input manifest to private Linux storage."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

home = Path.home()
os.environ.update(PATH=str(home / ".cargo/bin") + os.pathsep + os.environ["PATH"],
                  CARGO_BUILD_JOBS="3", RAYON_NUM_THREADS="3", CARGO_ENCODED_RUSTFLAGS="")
gate, version = sys.argv[1:3]
if gate not in ("kani", "coverage", "mutants"):
    sys.exit("Unsupported WSL gate")

def check_supervisor(cli):
    if gate == "mutants":
        actual = subprocess.check_output([cli, "--version"], text=True).strip()
        if actual != f"cargo-reins {version}":
            sys.exit(f"WSL has {actual}. In WSL run cargo install cargo-reins --locked --version ={version}")
        print(actual, flush=True)

if len(sys.argv) == 4 and sys.argv[3] == "probe":
    if not (Path("crates/cargo-reins/Cargo.toml").is_file() or (home / ".cargo/bin/cargo-reins").is_file()):
        sys.exit("Install cargo-reins inside WSL before using this project")
    if not Path("crates/cargo-reins/Cargo.toml").is_file():
        check_supervisor(home / ".cargo/bin/cargo-reins")
    if gate == "mutants" and not os.access("/usr/bin/prlimit", os.X_OK):
        sys.exit("Install util-linux in WSL for /usr/bin/prlimit")
    print(subprocess.check_output(["rustc", "-vV"], text=True).strip(), flush=True)
    command = "llvm-cov" if gate == "coverage" else gate
    if gate == "kani":
        for program in ("cargo-kani", "kani"):
            path = Path(shutil.which(program) or program)
            if path.is_file():
                with path.open("rb") as stream:
                    print(program, hashlib.file_digest(stream, "sha256").hexdigest(), flush=True)
    sys.exit(subprocess.call(["cargo", command, "--version"]))

def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

files = json.load(sys.stdin)
with tempfile.TemporaryDirectory(prefix="reins-") as location:
    root = Path(location)
    for name, expected in files.items():
        rel = Path(name)
        if rel.is_absolute() or ".." in rel.parts or rel.is_symlink():
            sys.exit("Invalid snapshot path")
        dst = root / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(rel, dst)
        if digest(dst) != expected:
            sys.exit("Snapshot changed: " + name)
    if (root / "crates/cargo-reins/Cargo.toml").is_file():
        subprocess.run(["cargo", "build", "--locked", "-p", "cargo-reins"], cwd=root, check=True)
        cli = root / "target/debug/cargo-reins"
    else:
        cli = home / ".cargo/bin/cargo-reins"
        if not cli.is_file():
            sys.exit("WSL cargo-reins not installed in ~/.cargo/bin")
    print("WSL / Linux", subprocess.check_output(["rustc", "-vV"], text=True).strip(), flush=True)
    check_supervisor(cli)
    result = subprocess.run([cli, gate], cwd=root)
    if any(digest(root / name) != expected for name, expected in files.items()):
        sys.exit("Snapshot changed during WSL verification")
    sys.exit(result.returncode)
