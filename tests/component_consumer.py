"""Build a second, standalone Cargo application. Optionally test the registry release."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

SOURCE = r'''
use reins_verus_kernel::{append_bounded, append_decimal, append_decimal_line};
use std::{hint::black_box, io::{self, Read, Write}};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or(io::ErrorKind::InvalidInput)?;
    let phase = args.next().unwrap_or_default();
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let numbers: Vec<i64> = input.split_whitespace()
        .map(|s| s.parse().map_err(|_| io::ErrorKind::InvalidInput))
        .collect::<Result<_,_>>()?;
    let mut sink = Vec::new();
    let limit = input.len().saturating_add(32);
    let mut line = Vec::with_capacity(21);
    if phase == "construct" {
        for _ in 0..1000 {
            black_box(Vec::<u8>::with_capacity(black_box(limit)));
        }
        return Ok(());
    }
    for _ in 0..if phase == "repeat" {8} else {1} {
        sink.clear();
        for &n in black_box(&numbers) {
            match mode.as_str() {
                "reference" => sink.extend_from_slice(format!("{n}\n").as_bytes()),
                "checked" => {
                    line.clear();
                    append_decimal(&mut line, n);
                    line.push(10);
                    if line.len() > limit.saturating_sub(sink.len()) {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    sink.extend_from_slice(&line);
                }
                "verified" => {
                    line.clear();
                    append_decimal_line(&mut line, n);
                    if !append_bounded(&mut sink, &line, limit) {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                }
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
        }
        black_box(&sink);
    }
    io::stdout().write_all(&sink)
}
'''


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--registry", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir()
    manifest = Path(__file__).resolve().parents[1] / "crates/reins-verus-kernel"
    dep = '"=0.5.0"' if args.registry else '{ path = ' + json.dumps(str(manifest)) + ' }'
    (out / "Cargo.toml").write_text(
        '[workspace]\n[package]\nname="decimal-consumer"\nversion="0.1.0"\nedition="2021"\n'
        '[dependencies]\nreins-verus-kernel = ' + dep + '\n')
    (out / "src").mkdir()
    (out / "src/main.rs").write_text(SOURCE)
    env = dict(os.environ)
    env.pop("CARGO_TARGET_DIR", None)
    build = ["cargo", "build", "--release"]
    if not args.registry:
        build.append("--offline")
    subprocess.run(build, cwd=out, env=env, check=True)
    exe = "decimal-consumer" + (".exe" if os.name == "nt" else "")
    shutil.copy2(out / "target/release" / exe, out / exe)
    numbers = [-(2**63), 2**63-1, 0, -1, 1, *range(-50000, 50001)]
    (out / "input").write_bytes(" ".join(map(str, numbers)).encode())
    (out / "expected").write_bytes("".join(f"{i}\n" for i in numbers).encode())
    (out / "empty").write_bytes(b"")
    for mode in ("reference", "checked", "verified"):
        invalid = subprocess.run([out/exe, mode], input=b"01 x", capture_output=True)
        assert invalid.returncode and not invalid.stdout
    plan = '''
input="input"
expected="expected"
rounds=11
warmup=2
min_gain_pct=5
seconds=120
[[workload]]
name="construction_1000"
input="input"
expected="empty"
args=["construct"]
[[workload]]
name="reuse_8"
input="input"
expected="expected"
args=["repeat"]
'''
    for mode in ("reference", "checked", "verified"):
        plan += f'\n[[candidate]]\nname="{mode}"\nprogram="{exe}"\nargs=["{mode}"]\n'
    (out / "plan.toml").write_text("build=" + json.dumps(" ".join(build)) + "\n" + plan)
    cli = args.cli.resolve(strict=True)
    run = subprocess.check_output([cli, "bench", "plan.toml", "--out", "raw.json"], cwd=out)
    report = json.loads(run)
    for row in report["results"]:
        assert not row["error"], row
        for name, data in row["workloads"].items():
            print(row["name"], name, f'{data["median_ns"]/1e6:.3f} ms', data["max_kib"], "KiB")
    print("PASS exact stdout for", len(numbers), "integers plus malformed input")


if __name__ == "__main__":
    main()
