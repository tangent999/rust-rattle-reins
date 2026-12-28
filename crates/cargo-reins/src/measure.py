"""Reins measurement tools. Python 3.11+, standard library only."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import tomllib


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def keys(table, allowed):
    extra = set(table) - set(allowed.split())
    if extra:
        raise ValueError("Unknown setting: " + ", ".join(sorted(extra)))


def number(v, low=0):
    if type(v) not in (int, float) or not math.isfinite(v) or v < low:
        raise ValueError(f"Invalid non-negative setting: {v}")
    return v


def integer(v, low, high):
    if type(v) is not int or not low <= v <= high:
        raise ValueError(f"Expected integer between {low} and {high}, got {v}")
    return v


def strings(v):
    if not isinstance(v, list) or not all(isinstance(x, str) and x for x in v):
        raise ValueError("Expected an array of nonempty strings")
    return v


def windows_peak(proc):
    # Read PeakWorkingSetSize while the process handle is still open.
    import ctypes as c
    class Counters(c.Structure):
        _fields_ = [("cb", c.c_uint32), ("faults", c.c_uint32),
                    ("peak", c.c_size_t), ("other", c.c_size_t * 7)]
    stats = Counters()
    stats.cb = c.sizeof(stats)
    if c.windll.psapi.GetProcessMemoryInfo(c.c_void_p(int(proc._handle)), c.byref(stats), stats.cb):
        return stats.peak // 1024
    return None


def run_program(command, workload, env, deadline):
    # Use regular files so a noisy candidate cannot exhaust supervisor RAM.
    with tempfile.TemporaryDirectory(prefix="reins-bench-") as where, \
            tempfile.TemporaryFile() as stdin, tempfile.TemporaryFile() as stdout:
        stdin.write(workload["data"])
        stdin.seek(0)
        if time.monotonic() >= deadline:
            raise TimeoutError("budget exhausted")
        start = time.perf_counter_ns()
        with subprocess.Popen(command, cwd=where, env=env, stdin=stdin, stdout=stdout,
                              stderr=subprocess.DEVNULL) as proc:
            left = max(0, deadline - time.monotonic())
            if os.name == "nt":
                try:
                    proc.wait(timeout=left)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    raise TimeoutError("budget exhausted")
                elapsed = time.perf_counter_ns() - start
                peak = windows_peak(proc)
            else:
                alarm = threading.Timer(left, proc.kill)
                alarm.start()
                try:
                    _, status, usage = os.wait4(proc.pid, 0)
                    proc.returncode = os.waitstatus_to_exitcode(status)
                    elapsed = time.perf_counter_ns() - start
                    peak = usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1)
                finally:
                    alarm.cancel()
        if time.monotonic() >= deadline:
            raise TimeoutError("budget exhausted")
        stdout.seek(0)
        if proc.returncode or hashlib.file_digest(stdout, "sha256").hexdigest() != workload["expected"]:
            raise ValueError(f'{workload["name"]}: exit={proc.returncode} or output mismatch')
        return elapsed, peak


def datasets(spec, root):
    entries = [{"name": "end_to_end", "input": spec["input"], "expected": spec["expected"]}]
    entries.extend(spec.get("workload", []))
    result = {}
    pinned = {}
    for row in entries:
        keys(row, "name input expected args")
        name = row["name"]
        if not isinstance(name, str) or not name or name in result:
            raise ValueError("Workloads must have unique names")
        inp = (root / row["input"]).resolve(strict=True)
        expected = (root / row["expected"]).resolve(strict=True)
        raw = inp.read_bytes()
        pinned[inp] = hashlib.sha256(raw).hexdigest()
        pinned[expected] = digest(expected)
        result[name] = dict(name=name, input=pinned[inp], expected=pinned[expected],
                            data=raw, args=strings(row.get("args", [])))
    return result, pinned


def candidates(spec, root, exploring):
    plans = spec["candidate"]
    if not plans:
        raise ValueError("Missing baseline")
    strategies = strings(spec.get("strategies", ["manual"]))
    cap = integer(spec.get("max_candidates", 10), 1, 1000)
    results = []
    for index, item in enumerate(plans[:cap + 1]):
        keys(item, "name program args strategy workspace bin threads")
        name = item["name"]
        if not isinstance(name, str) or not name or any(r["name"] == name for r in results):
            raise ValueError("Names must be unique and nonempty")
        strategy = item.get("strategy", "baseline" if not index else "manual")
        if (index and strategy not in strategies) or (not index and strategy != "baseline"):
            raise ValueError("Strategy not in plan: " + strategy)
        threads = integer(item.get("threads", spec.get("threads", 1)), 1, 65536)
        if threads > spec.get("threads", 65536):
            raise ValueError("Candidate exceeds thread policy")
        exe = (root / item["program"]).resolve(strict=True)
        workspace = str((root / item["workspace"]).resolve(strict=True)) if "workspace" in item else None
        if index and exploring and (not workspace or not item.get("bin")):
            raise ValueError("explore requires workspace and bin for every alternative")
        results.append(dict(name=name, argv=[str(exe), *strings(item.get("args", []))],
                            strategy=strategy, sha256=digest(exe), workspace=workspace,
                            bin=item.get("bin"), threads=threads, error=None, workloads={}))
    return results


def scope(row, policy):
    """Compare against a full, pinned Git commit including untracked sources."""
    if not policy.get("modules"):
        return []
    root = Path(row["workspace"])
    def git(*args):
        return subprocess.check_output(["git", "-C", str(root), *args])
    base = policy["base_commit"]
    if len(base) not in (40, 64) or any(c not in "0123456789abcdef" for c in base):
        raise ValueError("modules requires the full base_commit hash")
    if Path(git("rev-parse", "--show-toplevel").decode().strip()).resolve() != root:
        raise ValueError("Module checks require a Git root")
    changes = git("diff", "--no-renames", "--name-only", "-z", base, "--")
    changes += git("ls-files", "-z", "--others", "--exclude-standard")
    files = sorted(x for x in changes.decode().split("\0") if x)
    for path in files:
        if not any(path == m or path.startswith(m + "/") for m in policy["modules"]):
            raise ValueError("Outside allowed modules: " + path)
    return files


def record(workload, row, plan, deadline, keep):
    if row["error"]:
        return
    env = os.environ.copy()
    if plan.get("threads") or row["threads"] != 1:
        for key in ("RAYON_NUM_THREADS", "OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS"):
            env[key] = str(row["threads"])
    try:
        elapsed, peak = run_program(row["argv"] + workload["args"], workload, env, deadline)
    except (OSError, ValueError) as e:
        row.update(error=str(e), decision="rejected")
        return
    if keep:
        samples = row["workloads"][workload["name"]]
        samples["samples_ns"].append(elapsed)
        if peak is not None:
            samples["peak_kib"].append(peak)


def summarize(row, rounds):
    for samples in row["workloads"].values():
        values = samples["samples_ns"]
        if len(values) == rounds:
            median = statistics.median(values)
            samples.update(median_ns=median, min_ns=min(values), max_ns=max(values),
                           mad_ns=statistics.median(abs(t - median) for t in values),
                           max_kib=max(samples["peak_kib"]) if len(samples["peak_kib"]) == rounds else None)
        elif not row["error"]:
            row["error"] = "incomplete samples"
    row.update(row["workloads"]["end_to_end"])


def assess(base, item, minimum, memory):
    delta = base["median_ns"] - item["median_ns"]
    item["gain_pct"] = delta * 100 / base["median_ns"]
    if memory is not None:
        if not base["max_kib"] or not item["max_kib"]:
            return "missing_memory_measurement"
        if item["max_kib"] > base["max_kib"] * (1 + memory / 100):
            return "over_memory_limit"
    if abs(delta) <= 2 * (item["mad_ns"] + base["mad_ns"]):
        return "uncertain"
    return "eligible" if item["gain_pct"] >= minimum else "below_target"


def compare(report):
    base, *others = report["results"]
    if base["error"]:
        report.update(decision="invalid_baseline", best=None)
        return report
    best = base
    for item in others:
        if item["error"] or item.get("decision") in ("verification_failed", "unmatched_delivery", "incomplete"):
            continue
        control = item.get("control", base)
        for name, data in item["workloads"].items():
            ref = control["workloads"][name]
            data["decision"] = assess(ref, data, report["minimum"], report["memory"])
        verdict = item["workloads"]["end_to_end"]["decision"]
        for name in report["required"]:
            test = item["workloads"][name]["decision"]
            if test != "eligible":
                verdict = test
                break
        for value in item["workloads"].values():
            if value["decision"] in ("missing_memory_measurement", "over_memory_limit"):
                verdict = value["decision"]
                break
        item.update(decision=verdict, gain_pct=item["workloads"]["end_to_end"]["gain_pct"])
        if verdict == "eligible" and item["gain_pct"] > best.get("gain_pct", 0):
            best = item
    report.update(best=best["name"], decision="keep_baseline" if best is base else "candidate_for_verification")
    return report


def verify_candidates(report, supervisor, lock, log_dir):
    # The search deadline covers screening. Verification is separate, never
    # abbreviated to meet the performance budget. Test fastest first.
    items = sorted((r for r in report["results"][1:] if r.get("decision") == "eligible"),
                   key=lambda r: -r["gain_pct"])
    report.update(best=report["results"][0]["name"], decision="keep_baseline")
    for i, item in enumerate(items):
        if digest(lock) != report["baseline_sha256"]:
            raise ValueError("Changed external lock")
        command = [supervisor, "verify", "--fresh", "--json", "--baseline", str(lock)]
        proc = subprocess.run(command, cwd=item["workspace"], capture_output=True)
        log = log_dir / f"verify-{i}.json"
        log.write_bytes(proc.stdout)
        log.with_suffix(".stderr").write_bytes(proc.stderr)
        item["verification"] = dict(command=command, log=str(log), exit=proc.returncode)
        if proc.returncode:
            item["decision"] = "verification_failed" if proc.returncode == 1 else "incomplete"
            continue
        receipt = json.loads(proc.stdout)
        artifact = receipt["artifacts"].get(item["bin"])
        if (receipt["status"] != "passed" or receipt["delivery_status"] != "completed"
                or not artifact or item["sha256"] != artifact["sha256"]
                or digest(Path(artifact["path"])) != item["sha256"]):
            item["decision"] = "unmatched_delivery"
            continue
        if scope(item, report["policy"]) != item["changed_files"]:
            raise ValueError("Candidate scope changed")
        item["decision"] = "verified"
        report.update(best=item["name"], decision="verified_candidate", delivery=artifact)
        break


def measure(args):
    path = args.plan.resolve(strict=True)
    exploring = args.action == "explore"
    initial_plan = digest(path)
    spec = tomllib.loads(path.read_text(encoding="utf-8"))
    keys(spec, "input expected rounds warmup seconds max_candidates min_gain_pct max_rss_growth_pct "
               "strategies candidate build workload required threads modules base_commit baseline")
    rounds = integer(spec.get("rounds", 9), 3, 1000)
    warm = integer(spec.get("warmup", 2), 0, 100)
    if "threads" in spec:
        integer(spec["threads"], 1, 65536)
    workloads, pinned = datasets(spec, path.parent)
    pinned[path] = initial_plan
    results = candidates(spec, path.parent, exploring)
    required = strings(spec.get("required", []))
    if exploring:
        if "holdout" not in workloads or workloads["holdout"]["input"] == workloads["end_to_end"]["input"]:
            raise ValueError("explore needs a distinct holdout workload")
        if "holdout" not in required:
            required.append("holdout")
        lock = (path.parent / spec["baseline"]).resolve(strict=True)
        pinned[lock] = digest(lock)
    if set(required) - workloads.keys():
        raise ValueError("Unknown required workload")
    if spec.get("modules") and not exploring:
        raise ValueError("Use explore for module restrictions")
    policy = dict(modules=strings(spec.get("modules", [])), base_commit=spec.get("base_commit"),
                  threads=spec.get("threads"), max_candidates=spec.get("max_candidates", 10),
                  seconds=number(spec.get("seconds", 180), 0.1), strategies=spec.get("strategies", ["manual"]))
    build = spec.get("build", "not supplied")
    if not isinstance(build, str) or not build.strip() or (exploring and build == "not supplied"):
        raise ValueError("build must describe the build command")
    for i, row in enumerate(results):
        pinned[Path(row["argv"][0])] = row["sha256"]
        row["changed_files"] = scope(row, policy) if i else []
        row["workloads"] = {name: dict(samples_ns=[], peak_kib=[]) for name in workloads}
    identity = dict(host=platform.node(), platform=platform.platform(), processor=platform.processor(),
                    supervisor=digest(Path(os.environ["REINS_SUPERVISOR"])) if "REINS_SUPERVISOR" in os.environ else None,
                    machine=platform.machine(), python=platform.python_version(), rounds=rounds,
                    warmup=warm, metric="end-to-end process wall ns", memory="peak direct process KiB",
                    workloads={n: {k: v for k, v in w.items() if k != "data"} for n, w in workloads.items()})
    combined = hashlib.sha256(json.dumps({str(k): v for k, v in pinned.items()},
                                        sort_keys=True).encode()).hexdigest()
    if args.seal:
        return dict(plan=initial_plan, pin=combined, policy=policy, environment=identity,
                    build=build, programs=results, baseline_sha256=pinned.get(lock) if exploring else None)
    if (exploring or args.pin) and args.pin != combined:
        raise ValueError("Missing or stale --pin. Review the plan, executables and inputs with --seal")
    report = dict(schema=3, action=args.action, environment=identity, plan=initial_plan, pin=combined, policy=policy,
                  build=build, results=results, required=required,
                  untried=[x["name"] for x in spec["candidate"][len(results):]],
                  minimum=number(spec.get("min_gain_pct", 0)),
                  memory=number(spec["max_rss_growth_pct"]) if "max_rss_growth_pct" in spec else None,
                  replay=[os.environ.get("REINS_SUPERVISOR", "cargo-reins"), args.action, str(path),
                          "--pin", combined, "--out", "NEW-REPORT.json"])
    if exploring:
        report["baseline_sha256"] = pinned[lock]
    if args.require_gain:
        report["replay"].append("--require-gain")
    start = time.monotonic()
    deadline = start + policy["seconds"]
    # Each exploration trial is complete before the next starts. If time runs
    # out we can still verify the best completed trial. Retain paired controls.
    def screen(batch):
        for i in range(-1, warm + rounds):
            for workload in workloads.values():
                for row in (batch if i % 2 == 0 or i < 0 else reversed(batch)):
                    record(workload, row, policy, deadline, i >= warm)
            if time.monotonic() >= deadline or batch[0]["error"]:
                break
        for row in batch:
            summarize(row, rounds)
    if exploring:
        if len(results) < 2:
            raise ValueError("explore requires at least one alternative")
        for i, row in enumerate(results[1:]):
            if time.monotonic() >= deadline:
                row.update(error="budget exhausted", decision="not_run")
                continue
            control = dict(results[0], workloads={name: dict(samples_ns=[], peak_kib=[]) for name in workloads})
            screen([control, row])
            if i == 0:
                results[0] = control
            if control["error"]:
                row.update(error="invalid paired baseline", decision="rejected")
                break
            row["control"] = control
    else:
        screen(results)
    report["screen_seconds"] = time.monotonic() - start
    report["stop"] = ("budget" if time.monotonic() >= deadline else
                      "candidate_limit" if report["untried"] else "completed")
    for row in results:
        if "median_ns" not in row and not row["error"]:
            row.update(error="not run", decision="not_run")
    compare(report)
    if exploring and report["decision"] == "candidate_for_verification":
        folder = Path(str(args.out.resolve()) + ".evidence")
        folder.mkdir()
        verify_candidates(report, os.environ["REINS_SUPERVISOR"], lock, folder)
    if any(digest(k) != v for k, v in pinned.items()):
        raise ValueError("Plan, workload, baseline or program changed during run")
    return report


def merge(paths):
    first = None
    for path in paths:
        r = json.loads(path.read_text("utf-8"))
        if r.get("schema") != 3 or not r["results"]:
            raise ValueError("Expected a 0.5 benchmark report")
        for item in r["results"]:
            if not item["error"]:
                summarize(item, r["environment"]["rounds"])
                if "control" in item:
                    summarize(item["control"], r["environment"]["rounds"])
        if "delivery" not in r:
            compare(r)
        if first is None:
            first = r
            continue
        if any(r[k] != first[k] for k in ("environment", "action", "build", "memory", "minimum", "required", "policy")):
            raise ValueError("Incompatible workloads, build, host or thresholds")
        a, b = first["results"][0], r["results"][0]
        if (a["sha256"] != b["sha256"] or a["argv"][1:] != b["argv"][1:] or b["error"]
                or a["threads"] != b["threads"]):
            raise ValueError("Cannot combine different or failed baselines")
        # Additional runs remain paired with their own baseline and thresholds.
        first.setdefault("additional_runs", []).append(r)
    if first.get("additional_runs"):
        extra = first.pop("additional_runs")
        return dict(decision="paired_runs", runs=[first, *extra])
    # Comparison never promotes a failed or unverified delivery.
    return first


def main():
    parser = argparse.ArgumentParser(description="Reins performance experiments")
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ("bench", "explore"):
        p = sub.add_parser(name)
        p.add_argument("plan", type=Path)
        p.add_argument("--out", type=Path)
        p.add_argument("--pin")
        p.add_argument("--seal", action="store_true")
        p.add_argument("--require-gain", action="store_true", help="return 1 if no candidate meets the plan")
    sub.add_parser("compare").add_argument("reports", nargs="+", type=Path)
    args = parser.parse_args()
    if args.action == "compare":
        out = merge(args.reports)
    else:
        if not args.seal and (not args.out or args.out.exists()):
            raise ValueError("Provide a new --out filename")
        out = measure(args)
        if not args.seal:
            with args.out.open("x", encoding="utf-8") as stream:
                json.dump(out, stream, indent=2)
    print(json.dumps(out, indent=2))
    for trial in out.get("runs", [out]):
        if trial.get("stop") == "budget" or any(
                x.get("decision") in ("incomplete", "missing_memory_measurement") for x in trial.get("results", [])):
            return 2
        if trial.get("decision") == "invalid_baseline":
            return 1
        if getattr(args, "require_gain", False) and trial.get("decision") == "keep_baseline":
            return 1
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, TypeError, KeyError, RuntimeError, subprocess.SubprocessError) as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(2)
