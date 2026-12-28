"""Optional Reins measurement tools. Python 3.11+, standard library only."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import tomllib


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def disassembler():
    for name in ("llvm-objdump", "objdump"):
        tool = shutil.which(name)
        if tool:
            return tool
    libdir = subprocess.check_output(
        ["rustc", "--print", "target-libdir"], text=True).strip()
    tool = shutil.which("llvm-objdump", path=str(Path(libdir).parent / "bin"))
    if not tool:
        raise RuntimeError("Install llvm-tools-preview for the active Rust toolchain")
    return tool


def inspect_binary(binary, symbol):
    tool = disassembler()
    output = subprocess.check_output(
        [tool, "-d", "-C", "--no-show-raw-insn", str(binary)],
        encoding="utf-8", errors="replace")
    report = dict(path=str(binary), sha256=digest(binary), function=symbol,
                  tool=tool, result="unknown", scope="direct references in one symbol")
    chunks = re.split(r"(?m)^\s*[0-9a-fA-F]+ <(.+)>:\s*$", output)
    bodies = [body for label, body in zip(chunks[1::2], chunks[2::2])
              if label == symbol or re.sub(r"::h[0-9a-f]{16}$", "", label) == symbol]
    if len(bodies) != 1:
        return dict(report, reason="symbol missing, inlined, stripped or ambiguous")
    body = bodies[0]
    instructions = re.findall(r"(?m)^\s*([a-f0-9]+):\s+([a-z][\w.]*)[ \t]*([^\n]*)", body)
    if not instructions:
        return dict(report, reason="could not decode instructions")
    addresses = {int(row[0], 16) for row in instructions}
    unresolved = []
    for addr, op, args in instructions:
        if re.fullmatch(r"callq?|j\w+|b(?:\.\w+|l|lr|r)?|[ct]bn?z", op):
            dest = re.match(r"(?:0x)?([a-f0-9]+)(?:\s|$)", args)
            if not dest or int(dest[1], 16) not in addresses:
                unresolved.append(f"{addr}: {op} {args}")
    patterns = dict(bounds="panic_bounds_check|slice_index_fail", panic="panic|assert_failed",
                    overflow="panic_const_.*overflow", allocation="__rust_(?:re)?alloc|RawVec.*grow",
                    zeroing="memset|write_bytes", formatting="core::fmt|alloc::fmt",
                    division=r"\b(?:i|u|s)?div[lq]?\b", vector_registers=r"\b(?:[xyz]mm\d+|v\d+\.)")
    evidence = {k: [s.strip() for s in body.splitlines() if re.search(pattern, s)]
                for k, pattern in patterns.items()}
    supported = any(arch in output.lower() for arch in ("x86-64", "x86_64", "aarch64", "arm64"))
    result = "found" if evidence["bounds"] else (
        "unknown" if unresolved or not supported else "no_direct_reference")
    return dict(report, instructions=len(instructions), result=result, references=evidence,
                unresolved=unresolved, counts={k: len(v) for k, v in evidence.items()})


def keys(table, allowed):
    extra = set(table) - set(allowed.split())
    if extra:
        raise ValueError("Unknown setting: " + ", ".join(sorted(extra)))


def number(v, low=0):
    if type(v) not in (int, float) or not math.isfinite(v) or v < low:
        raise ValueError(f"Invalid non-negative setting: {v}")
    return v


def measure(config):
    path = Path(config).resolve()
    initial_plan = digest(path)
    spec = tomllib.loads(path.read_text(encoding="utf-8"))
    keys(spec, "input expected rounds warmup seconds max_candidates min_gain_pct max_rss_growth_pct strategies candidate build")
    rounds, warm = spec.get("rounds", 9), spec.get("warmup", 2)
    if type(rounds) is not int or type(warm) is not int or not 3 <= rounds <= 1000 or not 0 <= warm <= 100:
        raise ValueError("Expected 3..1000 rounds and 0..100 warmups")
    deadline = time.monotonic() + number(spec.get("seconds", 180), 0.1)
    inp = (path.parent / spec["input"]).resolve()
    expected = path.parent / spec["expected"]
    raw, correct = inp.read_bytes(), expected.read_bytes()
    identity = dict(input=hashlib.sha256(raw).hexdigest(), expected=hashlib.sha256(correct).hexdigest(), host=platform.node(),
                    platform=platform.platform(), processor=platform.processor(), rounds=rounds,
                    warmup=warm, metric="end-to-end process wall ns")
    build = spec.get("build", "not supplied")
    if not isinstance(build, str) or not build.strip():
        raise ValueError("build must describe the build command")
    candidates = spec["candidate"]
    cap = spec.get("max_candidates", 10)
    if type(cap) is not int or cap < 1 or not 1 <= len(candidates) <= cap + 1:
        raise ValueError("Expected one baseline plus at most max_candidates alternatives")
    results = []
    for index, item in enumerate(candidates):
        keys(item, "name program args strategy")
        strategy = item.get("strategy", "baseline" if not index else "manual")
        if index and strategy not in spec.get("strategies", ["manual"]):
            raise ValueError("Strategy not in plan: " + strategy)
        exe = (path.parent / item["program"]).resolve(strict=True)
        args = [str(exe), *item.get("args", [])]
        results.append(dict(name=item["name"], argv=args, strategy=strategy, sha256=digest(exe),
                            samples_ns=[], peak_kib=[], error=None))
    if len({r["name"] for r in results}) != len(results):
        raise ValueError("Names must be unique")
    timer = Path("/usr/bin/time")
    can_rss = sys.platform == "linux" and timer.exists()
    for i in range(warm + rounds):
        for result in (results if i % 2 == 0 else reversed(results)):
            if result["error"]:
                continue
            with tempfile.TemporaryDirectory(prefix="reins-bench-") as where:
                command = result["argv"]
                rss = Path(where) / "rss"
                if can_rss:
                    command = [str(timer), "-f", "%M", "-o", str(rss)] + command
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    result["error"] = "budget exhausted"
                    continue
                start = time.perf_counter_ns()
                try:
                    proc = subprocess.run(command, cwd=where, input=raw, capture_output=True,
                                          timeout=remaining)
                except subprocess.TimeoutExpired:
                    result["error"] = "timeout"
                    continue
                duration = time.perf_counter_ns() - start
                if proc.returncode or proc.stdout != correct:
                    result["error"] = f"exit={proc.returncode} or output mismatch"
                    continue
                if i >= warm:
                    result["samples_ns"].append(duration)
                    if can_rss:
                        result["peak_kib"].append(int(rss.read_text().strip()))
    for r in results:
        if digest(Path(r["argv"][0])) != r["sha256"]:
            r["error"] = "program changed"
        if len(r["samples_ns"]) == rounds and not r["error"]:
            r["median_ns"] = statistics.median(r["samples_ns"])
            r["mad_ns"] = statistics.median(abs(t - r["median_ns"]) for t in r["samples_ns"])
            r["max_kib"] = max(r["peak_kib"], default=None)
    if initial_plan != digest(path) or digest(inp) != identity["input"] or digest(expected) != identity["expected"]:
        raise ValueError("Plan, workload or expected output changed during measurement")
    report = dict(environment=identity, plan=initial_plan, build=build, results=results,
                  minimum=number(spec.get("min_gain_pct", 0)),
                  memory=spec.get("max_rss_growth_pct"))
    return compare(report)


def compare(report):
    base, *others = report["results"]
    if base["error"]:
        report.update(decision="invalid_baseline", best=None)
        return report
    best = base
    for item in others:
        if item["error"]:
            continue
        delta = base["median_ns"] - item["median_ns"]
        item["gain_pct"] = delta * 100 / base["median_ns"]
        if report["memory"] is not None:
            limit = number(report["memory"])
            if not base["max_kib"] or not item["max_kib"]:
                item["decision"] = "missing_memory_measurement"
                continue
            if item["max_kib"] > base["max_kib"] * (1 + limit / 100):
                item["decision"] = "over_memory_limit"
                continue
        noise = 2 * (item["mad_ns"] + base["mad_ns"])
        if delta <= noise or item["gain_pct"] < report["minimum"]:
            item["decision"] = "uncertain" if abs(delta) <= noise else "below_target"
            continue
        item["decision"] = "eligible"
        if item["median_ns"] < best["median_ns"]:
            best = item
    report.update(best=best["name"], decision="keep_baseline" if best is base else "candidate_for_verification")
    return report

def setup(args):
    if not re.fullmatch(r"\d+\.\d+\.\d+", args.rust):
        raise ValueError("Pin a concrete Rust version")
    commands = [["rustup", "toolchain", "install", args.rust, "--profile", "minimal",
                 "--no-self-update", "--component", "clippy,rustfmt" +
                 (",llvm-tools-preview" if args.level != "L0" else "")]]
    versions = [args.rust, args.level]
    if args.level != "L0":
        versions.extend([args.coverage, args.mutants])
    if args.level == "L2":
        versions.append(args.kani)
    if not all(re.fullmatch(r"\d+\.\d+\.\d+", version) for version in versions[2:]):
        raise ValueError("Expected exact tool versions")
    folder = Path.home() / ".reins" / "tools" / "-".join(versions)
    if args.level != "L0":
        for name, version in [("cargo-llvm-cov", args.coverage), ("cargo-mutants", args.mutants)]:
            commands.append(["cargo", "+" + args.rust, "install", "--locked", "--root",
                             str(folder), "--version", "=" + version, name])
    if args.level == "L2":
        commands.append(["cargo", "+" + args.rust, "install", "--locked", "--root",
                         str(folder), "--version", "=" + args.kani, "kani-verifier"])
    if args.apply:
        for cmd in commands:
            subprocess.run(cmd, check=True, stdout=sys.stderr)
    return dict(commands=commands, applied=args.apply, bin=str(folder / "bin"),
                hints=["Select with RUSTUP_TOOLCHAIN and a session-local PATH.",
                       "Run cargo kani setup in Linux/WSL for L2.",
                       "For L3 point CARGO_VERUS at a reviewed release matching Rust and vstd."])


def main():
    parser = argparse.ArgumentParser(description="Local, optional Reins tools")
    sub = parser.add_subparsers(dest="action", required=True)
    bench = sub.add_parser("bench")
    bench.add_argument("plan")
    bench.add_argument("--out", type=Path, required=True)
    comparison = sub.add_parser("compare")
    comparison.add_argument("reports", nargs="+", type=Path)
    code = sub.add_parser("codegen")
    code.add_argument("binary", type=Path)
    code.add_argument("symbol")
    code.add_argument("--require-no-direct-bounds", action="store_true")
    install = sub.add_parser("setup")
    install.add_argument("--level", choices=("L0", "L1", "L2", "L3"), default="L0")
    install.add_argument("--rust", default="1.100.1")
    install.add_argument("--coverage", default="0.9.4")
    install.add_argument("--mutants", default="27.1.0")
    install.add_argument("--kani", default="0.69.0")
    install.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    status = 0
    if args.action == "codegen":
        out = inspect_binary(args.binary, args.symbol)
        if args.require_no_direct_bounds:
            status = {"unknown": 2, "found": 1, "no_direct_reference": 0}[out["result"]]
    elif args.action == "bench":
        if args.out.exists():
            raise ValueError("Use a new report filename")
        out = measure(args.plan)
        with args.out.open("x", encoding="utf-8") as stream:
            json.dump(out, stream, indent=2)
        status = int(out["decision"] == "invalid_baseline")
    elif args.action == "compare":
        reports = [json.loads(p.read_text(encoding="utf-8")) for p in args.reports]
        first = reports[0]
        if any(r["environment"] != first["environment"] or r["minimum"] != first["minimum"]
               or r["memory"] != first["memory"] for r in reports):
            raise ValueError("Incompatible inputs, measurement host or thresholds")
        for additional in reports[1:]:
            original, other = first["results"][0], additional["results"][0]
            if (original["sha256"] != other["sha256"] or original["argv"][1:] != other["argv"][1:]
                    or other["error"] or first.get("build") != additional.get("build")):
                raise ValueError("Cannot combine different or failed baselines")
            first["results"].extend(additional["results"][1:])
        out = compare(first)
        status = int(out["decision"] == "invalid_baseline")
    else:
        out = setup(args)
    print(json.dumps(out, ensure_ascii=True, indent=2))
    return status


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, TypeError, KeyError, RuntimeError, subprocess.SubprocessError) as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(2)
