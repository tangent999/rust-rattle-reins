"""Inspect the delivered binary. Evidence is scoped to a single symbol."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

CHECKS = {
    "bounds": r"panic_bounds_check|slice_(?:end_|start_)?index_.*fail|slice_index_fail|slice_end_index_len_fail",
    "overflow": r"panic_const_.*overflow|capacity_overflow",
    "panic": r"panic|assert_failed",
    "allocation": r"__rust_(?:re)?alloc|RawVec.*grow|alloc::alloc::(?:re)?alloc|\b(?:malloc|calloc|realloc)\b",
    "reallocation": r"realloc|RawVec.*grow|reserve_for_push",
    "zeroing": r"memset|write_bytes|bzero",
    "formatting": r"core::fmt|alloc::fmt|write_fmt",
    "division": r"\b(?:i|u|s)?div[lq]?\b",
    "vector_registers": r"\b(?:[xyz]mm\d+|v\d+\.)",
}
TRANSFER = re.compile(r"callq?|j\w+|loop\w*|b(?:\.\w+|l|lr|r)?|[ct]bn?z")
LABEL = re.compile(r"(?m)^[ \t]*[0-9a-fA-F]+ <(.+)>:[ \t]*$")
ROW = re.compile(r"^\s*([a-fA-F0-9]+):\s+([a-z][\w.]*)\s*(.*)$")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def disassembler():
    for name in ("llvm-objdump", "objdump"):
        tool = shutil.which(name)
        if tool:
            return tool
    libdir = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
    tool = shutil.which("llvm-objdump", path=str(Path(libdir).parent / "bin"))
    if not tool:
        raise RuntimeError("Install llvm-tools-preview for the active Rust toolchain")
    return tool


def inspect_text(output, symbol):
    unknown = dict(result="unknown", checks={k: "unknown" for k in CHECKS})
    if not re.search(r"file format \S*(?:x86-64|x86_64|aarch64|arm64)", output.lower()):
        return dict(unknown, reason="unsupported architecture")
    chunks = LABEL.split(output)
    bodies = [body for label, body in zip(chunks[1::2], chunks[2::2])
              if label == symbol or re.sub(r"::h[0-9a-f]{16}$", "", label) == symbol]
    if len(bodies) != 1:
        return dict(unknown, reason="symbol missing, inlined, stripped or ambiguous")
    rows = []
    for line in bodies[0].splitlines():
        if line.startswith("Disassembly of section"):
            break
        if not line.strip():
            continue
        row = ROW.fullmatch(line)
        if not row or "(bad)" in line or "<unknown>" in line:
            return dict(unknown, reason="incomplete instruction decoding", line=line)
        rows.append(row.groups())
    if not rows:
        return dict(unknown, reason="empty function")
    addresses = {int(row[0], 16) for row in rows}
    unresolved, branches = [], []
    evidence = {k: [] for k in CHECKS}
    has_exit = False
    for addr, op, args in rows:
        line = f"{addr}: {op} {args}".strip()
        if op in ("ret", "retq", "retab"):
            has_exit = True
        if TRANSFER.fullmatch(op):
            branches.append(line)
            operand = args.split(",")[-1].strip() if op.startswith(("cb", "tb")) else args
            dest = re.match(r"(?:0x)?([a-fA-F0-9]+)(?:\s|$)", operand)
            if not dest or int(dest[1], 16) not in addresses:
                unresolved.append(line)
        elif op.startswith(("bra", "blra", "syscall", "lcall", "ljmp", "notrack")):
            unresolved.append(line)
        for key, pattern in CHECKS.items():
            if re.search(pattern, line):
                evidence[key].append(line)
    checks = {key: ("found" if lines else "unknown" if unresolved or not has_exit
                    else "no_direct_reference") for key, lines in evidence.items()}
    return dict(instructions=len(rows), result=checks["bounds"], checks=checks,
                references=evidence, unresolved=unresolved, branches=branches,
                counts={k: len(v) for k, v in evidence.items()})


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["codegen"])
    parser.add_argument("binary", type=Path)
    parser.add_argument("symbol")
    parser.add_argument("--require-no-direct-bounds", action="store_true")
    parser.add_argument("--forbid", choices=CHECKS, action="append", default=[])
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    before = digest(binary)
    tool = disassembler()
    command = [tool, "-d", "-C", "--no-show-raw-insn", str(binary)]
    output = subprocess.check_output(command, encoding="utf-8", errors="replace")
    if digest(binary) != before:
        raise ValueError("binary changed while inspecting")
    report = inspect_text(output, args.symbol)
    required = sorted(set(args.forbid + (["bounds"] if args.require_no_direct_bounds else [])))
    report.update(path=str(binary), sha256=before, function=args.symbol, required=required,
                  tool=tool, command=command, scope="direct references in one symbol only")
    print(json.dumps(report, indent=2))
    results = [report["checks"][key] for key in required]
    return 1 if "found" in results else 2 if "unknown" in results else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(2)
