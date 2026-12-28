"""Compare two Sculta Release builds. Validate bytes before measuring process time."""
import argparse
import hashlib
import json
import os
import platform
from pathlib import Path
from statistics import median
import subprocess
import sys
import time
import tempfile

def sha(data):
    return hashlib.sha256(data).hexdigest()

def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--old", type=Path, required=True)
    parser.add_argument("--new", type=Path, required=True)
    parser.add_argument("--rounds", type=int, default=9)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cpu", type=int, default=2)
    parser.add_argument("--disk", action="store_true")
    parser.add_argument("scripts", type=Path)
    a = parser.parse_args()
    sys.path.insert(0, str(a.scripts.resolve()))
    from bench_demo_watch import PARTS
    from bench_ultra_complex import build_parts, pin_to_cpu
    if a.rounds < 1 or a.old.resolve() == a.new.resolve():
        parser.error("Use different builds and a positive round count")
    pin_to_cpu(a.cpu)
    programs = {"cli":"sculta-reins", "horo":"sculta-horology-reins"}
    exe = [{k:(p / (v+(".exe" if os.name=="nt" else ""))).resolve(strict=True)
            for k,v in programs.items()} for p in (a.old,a.new)]
    report = {"platform":platform.platform(),"cpu":a.cpu,"sink":"file" if a.disk else "null",
              "rounds":a.rounds,"binaries":[{k:sha(f.read_bytes()) for k,f in s.items()} for s in exe]}
    for suite, cases in (("large", [(n,k,v) for n,k,_,v in build_parts()]), ("watch", PARTS)):
        results = {}
        for name,key,args in cases:
            expected = subprocess.run([exe[0][key],*args],capture_output=True,check=True)
            actual = subprocess.run([exe[1][key],*args],capture_output=True,check=True)
            if not expected.stdout or expected.stdout != actual.stdout or expected.stderr or actual.stderr:
                raise RuntimeError(f"Output mismatch or diagnostic in {name}")
            results[name] = {"bytes":len(expected.stdout), "sha256":sha(expected.stdout),
                             "before_ms":[],"after_ms":[]}
            del expected,actual
        print(f"{suite}: {len(cases)} exact matches, {sum(s['bytes'] for s in results.values()):,} bytes",flush=True)
        totals = [[],[]]
        for i in range(a.rounds):
            for j in ([0,1] if i%2==0 else [1,0]):
                total = 0
                for name,key,args in cases:
                    cmd = [exe[j][key],*args]
                    with (tempfile.TemporaryFile(dir=a.out.parent) if a.disk else open(os.devnull,"wb")) as sink:
                        start = time.perf_counter_ns()
                        result = subprocess.run(cmd,stdout=sink,stderr=subprocess.PIPE,check=True)
                        ms = (time.perf_counter_ns()-start)/1e6
                        if result.stderr:
                            raise RuntimeError(result.stderr)
                        if a.disk and sink.tell()!=results[name]["bytes"]:
                            raise RuntimeError("File size mismatch")
                    results[name][["before_ms","after_ms"][j]].append(ms)
                    total += ms
                totals[j].append(total)
        def stats(before,after):
            return {"before_median_ms":round(median(before),3),
                    "after_median_ms":round(median(after),3),
                    "time_change_pct":round(100*(median(after)/median(before)-1),2),
                    "faster_pairs":sum(new<old for old,new in zip(before,after))}
        for r in results.values():
            r.update(stats(r["before_ms"],r["after_ms"]))
        summary = stats(*totals)
        print(suite,summary,flush=True)
        report[suite] = {**summary,"totals_ms":totals,"parts":results}
        a.out.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")

if __name__=="__main__":
    run()
