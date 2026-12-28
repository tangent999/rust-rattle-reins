"""Preview or apply an isolated, exact-version toolset. No global defaults."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

VERUS = "0.2026.12.20.7c69201"
VSTD = "0.0.0-2026-12-20-0236"
WINDOWS = os.name == "nt"


def output(*args):
    p = subprocess.run(args, capture_output=True, text=True)
    return p.stdout.strip() if not p.returncode else ""


def requested(level):
    policy = Path(".reins.toml")
    spec = Path("reins-acceptance.toml")
    hotspot = spec.exists() and bool(tomllib.loads(spec.read_text("utf8")).get("hotspot"))
    if level or not policy.is_file():
        return {level or "L0"}, False, hotspot
    cfg = tomllib.loads(policy.read_text("utf8"))
    levels = cfg.get("levels", {})
    scope = cfg.get("scope", {})
    if scope.get("mode") == "packages":
        levels = {p: levels.get(p, "L0") for p in scope["include"]}
    return set(levels.values()) or {"L0"}, cfg.get("l3", {}).get("also_require_kani"), hotspot


def profile(args):
    levels, extra, hotspot = requested(args.level)
    if not levels <= {"L0", "L1", "L2", "L3"}:
        raise ValueError("Unknown project assurance level")
    need_kani = "L2" in levels or ("L3" in levels and extra)
    need_verus = "L3" in levels
    selected = args.rust or "1.100.1"
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-(?:x86_64|aarch64)-[a-z0-9-]+)?", selected):
        raise ValueError("Pin a concrete Rust version, optionally with a host triple")
    installed = [x.split()[0] for x in output("rustup", "toolchain", "list").splitlines() if x]
    host = output("rustup", "show", "active-toolchain").split(" ", 1)[0]
    triple = re.search(r"(?:x86_64|aarch64)-[a-z0-9-]+$", host)
    rust = selected
    if "-" not in rust and triple:
        target = triple[0]
        if need_verus and WINDOWS and not args.rust:
            target = target.replace("-gnu", "-msvc")
        rust += "-" + target
    wsl = WINDOWS and ("gnu" in rust or "REINS_WSL" in os.environ)
    jobs = {}
    bridge = []
    if levels - {"L0"}:
        jobs["cargo-llvm-cov"] = args.coverage
    if levels & {"L1", "L2"}:
        jobs["cargo-mutants"] = args.mutants
    if wsl:
        bridge.extend(jobs)
        jobs.clear()
    if need_kani:
        if WINDOWS:
            bridge.append("kani-verifier")
        else:
            jobs["kani-verifier"] = args.kani
    for version in (args.coverage, args.mutants, args.kani):
        if not re.fullmatch(r"\d+\.\d+\.\d+", version):
            raise ValueError("Use exact tool versions")
    components = ["rustfmt", "clippy"]
    if hotspot or args.codegen or "cargo-llvm-cov" in jobs:
        components.append("llvm-tools-preview")
    available = output("rustup", "component", "list", "--installed", "--toolchain", rust) if rust in installed else ""
    missing = [c for c in components if not any(line.startswith(c + "-") for line in available.splitlines())]
    commands = []
    if rust not in installed:
        commands.append(["rustup", "toolchain", "install", rust, "--profile", "minimal",
                         "--no-self-update", "--component", ",".join(components)])
    elif missing:
        commands.append(["rustup", "component", "add", "--toolchain", rust, *missing])
    spec = dict(rust=rust, components=components, native=jobs, wsl=bridge,
                wsl_versions={k:v for k,v in (("cargo-llvm-cov",args.coverage),("cargo-mutants",args.mutants),("kani-verifier",args.kani)) if k in bridge},
                verus=VERUS if need_verus else None, vstd=VSTD if need_verus else None)
    key = hashlib.sha256(json.dumps(spec, sort_keys=True).encode()).hexdigest()[:16]
    root = Path.home() / ".reins" / "tools" / (rust + "-" + key)
    env = {"RUSTUP_TOOLCHAIN": rust}
    existing = {}
    errors = []
    if need_verus:
        local = Path("target/tools/verus")
        name = "cargo-verus.exe" if WINDOWS else "cargo-verus"
        path = args.verus or os.getenv("CARGO_VERUS") or shutil.which(name) or next(local.glob("*/" + name), None)
        if path:
            binary = Path(path).resolve(strict=True)
            version = json.loads(binary.with_name("version.json").read_text("utf8"))["verus"]
            if version["version"] != VERUS or version["toolchain"].split()[0] != rust:
                errors.append("Verus needs " + version["toolchain"].split()[0] + " and the pinned release " + VERUS)
            env["CARGO_VERUS"] = str(binary)
        else:
            errors.append("Provide --verus PATH_TO_CARGO_VERUS from reviewed release " + VERUS)
        lock = Path("Cargo.lock")
        if lock.exists():
            versions = {p["version"] for p in tomllib.loads(lock.read_text("utf8"))["package"] if p["name"] == "vstd"}
            if versions and versions != {VSTD}:
                errors.append("Incompatible vstd: " + str(sorted(versions)))
    for package, version in jobs.items():
        exe = "cargo-kani" if package == "kani-verifier" else package
        found = shutil.which(exe, path=str(root / "bin")) or shutil.which(exe)
        if found and version in output(found, "--version").split():
            existing[package] = found
            continue
        commands.append(["cargo", "+" + rust, "install", "--locked", "--root", str(root),
                         "--version", "=" + version, package])
    if "kani-verifier" in jobs and not (Path.home()/".kani"/("kani-" + args.kani)).is_dir():
        commands.append(["cargo", "+" + rust, "kani", "setup"])
    return dict(levels=sorted(levels), compatibility=spec, commands=commands, reused=existing,
                bin=str(root / "bin"), environment=env, errors=errors,
                free_mib=shutil.disk_usage(Path.home()).free // 2**20,
                estimated_working_mib=(2048 if missing else 0) + 2048 * len(commands),
                wsl_action="Run matching setup inside WSL and confirm with doctor" if bridge else None,
                applied=False)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["setup"])
    parser.add_argument("--level", choices=("L0", "L1", "L2", "L3"))
    parser.add_argument("--rust")
    parser.add_argument("--coverage", default="0.9.4")
    parser.add_argument("--mutants", default="27.1.0")
    parser.add_argument("--kani", default="0.69.0")
    parser.add_argument("--verus")
    parser.add_argument("--codegen", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--run", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    result = profile(args)
    env = dict(os.environ, **result["environment"])
    env["PATH"] = result["bin"] + os.pathsep + env["PATH"]
    if not result["errors"] and args.apply and result["commands"]:
        if not output("rustup", "default"):
            raise ValueError("Set a Rust default yourself before installing additional toolchains")
        for command in result["commands"]:
            subprocess.run(command, check=True, stdout=sys.stderr,
                           env=env if command[0] == "cargo" else os.environ)
        result["applied"] = True
    if args.run is not None:
        if not args.run or result["commands"] or result["errors"]:
            raise ValueError("Incomplete profile. Preview setup first: " + json.dumps(result))
        return subprocess.call([os.environ["REINS_SUPERVISOR"], *args.run], env=env)
    print(json.dumps(result, indent=2))
    return 2 if result["errors"] else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError) as e:
        print(json.dumps({"error": str(e)}))
        sys.exit(2)
