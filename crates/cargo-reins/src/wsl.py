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
gate = sys.argv[1]
if gate not in ("kani", "coverage", "mutants"):
    sys.exit("Unsupported WSL gate")
if len(sys.argv) == 3 and sys.argv[2] == "probe":
    if not (Path("crates/cargo-reins/Cargo.toml").is_file() or (home / ".cargo/bin/cargo-reins").is_file()):
        sys.exit("Install cargo-reins inside WSL before using this project")
    print(subprocess.check_output(["rustc", "-vV"], text=True).strip(), flush=True)
    command = "llvm-cov" if gate == "coverage" else gate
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
    result = subprocess.run([cli, gate], cwd=root)
    if any(digest(root / name) != expected for name, expected in files.items()):
        sys.exit("Snapshot changed during WSL verification")
    sys.exit(result.returncode)
