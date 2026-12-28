"""Rebuild Sculta controls and replay its benchmark scripts in a new directory."""

import argparse
from collections import Counter
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys


def run(*command, cwd=None):
    subprocess.run(command, check=True, cwd=cwd)


def controls(upstream, out, suffix):
    source = (upstream / "src/main.rt").read_text(encoding="utf-8")
    header, _, core = source.partition("\n")
    if header != "#![dialect(Rust)]":
        raise ValueError("Unexpected Sculta source. Check the upstream revision.")
    # Follow the meridian/src/compose.py extraction boundaries.
    watch = (upstream / "benchmarks/arm64/meridian/src/horology.inc").read_text(encoding="utf-8")
    profile = core[:core.index("struct Point")] + core[core.index("struct Mesh {"):core.index("fn budget(")] + watch
    for name, text in [("sculta-rattle", core), ("sculta-horology", profile)]:
        src = out / (name + ".rs")
        src.write_bytes(text.encode())
        for label, flags in [("official", ["-O"]), ("lto", ["-C", "opt-level=3", "-C", "lto=fat", "-C", "codegen-units=1"])]:
            (out / label).mkdir(exist_ok=True)
            run("rustc", "--edition=2021", "-D", "warnings", *flags, src, "-o", out / label / (name + suffix))


def volume(scripts, args, path):
    # Intercept each completed write before the Sculta driver removes its scratch files.
    sys.path.insert(0, str(scripts))
    import bench_10gb

    timed = bench_10gb.run_to_file
    hashes = {}
    counts = Counter()

    def checked(exe, args, out_path, meter, do_fsync):
        result = timed(exe, args, out_path, meter, do_fsync)
        if do_fsync:
            digest = bench_10gb.sha256_file(out_path)
            if hashes.setdefault(out_path.name, digest) != digest:
                raise RuntimeError(f"Output mismatch for {out_path.name}")
            counts[out_path.name] += 1
        return result

    bench_10gb.run_to_file = checked
    sys.argv = ["bench_10gb.py", *map(str, args), "--out-json", str(path)]
    bench_10gb.main()
    data = json.loads(path.read_text(encoding="utf-8"))
    if len(counts) != 24 or set(counts.values()) != {3}:
        raise RuntimeError("Expected the same 24 files from all three builds")
    data["disk_sha256"] = hashes
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for path in ("upstream", "sculta", "output"):
        parser.add_argument(path, type=Path)
    parser.add_argument("--volume", action="store_true", help="Also write 10.15 GiB per variant")
    parser.add_argument("--before", type=Path, help="Directory containing both pre-change executables")
    args = parser.parse_args()
    up, src, out = (p.resolve() for p in (args.upstream, args.sculta, args.output))
    scripts = src / "docs/scripts"
    out.mkdir(parents=True)
    work = out / "scratch"
    work.mkdir()
    tag, suffix = ("win", ".exe") if os.name == "nt" else ("linux", "")
    controls(up, out, suffix)
    run("cargo", "build", "--locked", "--release", "--bins", "--target-dir", out / "target", cwd=src)
    names = ["sculta-rattle", "sculta-horology"]
    bins = [out / label / (name + suffix) for label in ("official", "lto") for name in names]
    final = out / "target/release"
    bins.extend(final / (n + suffix) for n in ("sculta-reins", "sculta-horology-reins"))
    o, h, l, m, r, k = bins
    hashes = {str(p.relative_to(out)): sha256(p.read_bytes()).hexdigest() for p in bins}
    (out / "binaries.json").write_text(json.dumps(hashes, indent=2) + "\n", encoding="utf-8")
    bench = up / "benchmarks/arm64/native/bench"
    meter = []
    if not suffix:
        run("cc", "-O2", bench / "meter.c", "-o", out / "meter")
        meter = ["--meter", out / "meter"]
    cases = bench / "cases.txt"
    py = [sys.executable, "-B", "-X", "utf8"]
    run(*py, scripts / "check_compat.py", o, r, h, k, cases)
    run(*py, scripts / "run_cli_bench.py", "--platform-tag", tag, "--cases-txt", cases,
        "--official", o, "--lto", l, "--reins", r, "--horo-official", h,
        "--horo-lto", m, "--horo-reins", k, *meter, "--out-dir", out)
    common = ["--tag", tag, "--off-cli", o, "--off-horo", h, "--lto-cli", l,
              "--lto-horo", m, "--reins-cli", r, "--reins-horo", k, *meter]
    for suite in ("ultra_complex", "demo_watch"):
        run(*py, scripts / f"bench_{suite}.py", *common, "--tmp-dir", work,
            "--out-json", out / f"{suite}.json")
    box = out / "box-bench"
    shutil.copytree(scripts / "box-bench", box, ignore=shutil.ignore_patterns("target", "Cargo.lock"))
    manifest = box / "Cargo.toml"
    dependency = (src / "crates/sculta-kernel").as_posix()
    manifest.write_text(manifest.read_text(encoding="utf-8").replace("../../sculta-reins/crates/sculta-kernel", dependency), encoding="utf-8")
    shutil.copy2(src / "Cargo.lock", box / "Cargo.lock")
    run("cargo", "build", "--release", "--target-dir", box / "target", cwd=box)
    run(box / "target/release" / ("box-bench" + suffix), "--platform-tag", tag,
        "--tmp-dir", work, "--rounds", "10", "--out-json", out / "box.json")
    if args.before:
        run(*py, Path(__file__).with_name("paired.py"), scripts, "--old", args.before,
            "--new", final, "--rounds", "13", "--out", out / "paired.json")
    if args.volume:
        volume(scripts, [*common, "--work-dir", work], out / "volume.json")


if __name__ == "__main__":
    main()
