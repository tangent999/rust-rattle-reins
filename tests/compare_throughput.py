"""Compare paired throughput_bench logs on one host. No third-party packages."""
import argparse
import math
import re
from pathlib import Path
import statistics

NAMES = ["encode-rle", "encode-json", "encode-random", "decode-rle",
         "decode-json", "decode-random", "gather-4k", "gather-64k",
         "csr-4k", "csr-64k", "lower-bound-4k", "lower-bound-64k"]


def measurements(path):
    text = path.read_text(encoding="utf-8-sig")
    if not re.search(r"Bit-exact result agreement:\s+PASS\b", text):
        raise ValueError(f"{path}: missing benchmark completion")
    values = []
    expected = ["RLE-Heavy", "Structured JSON", "High-Entropy"] * 2 + [
        "Gather 4M -> 4K", "Gather 4M -> 64K", "CSR 32K", "CSR 32K",
        "BinarySearch 4K", "BinarySearch 64K",
    ]
    for line in text.splitlines():
        if not line.startswith(("RLE-Heavy", "Structured JSON", "High-Entropy",
                                "Gather 4M", "CSR 32K", "BinarySearch ")):
            continue
        # The optimized implementation immediately precedes its min/max range.
        pos = len(values)
        if pos >= len(expected) or not line.startswith(expected[pos]):
            raise ValueError(f"{path}: unexpected workload order")
        label = line.split("|")[0]
        if pos in (8, 9) and ("64K" in label) != (pos == 9):
            raise ValueError(f"{path}: unexpected CSR order")
        fields = re.split(r"\|\s*\[", line, maxsplit=1)
        if len(fields) != 2:
            raise ValueError(f"{path}: missing range")
        value = float(fields[0].split("|")[-1].split()[0])
        if not math.isfinite(value) or value <= 0:
            raise ValueError(f"{path}: invalid throughput")
        values.append(value)
    if len(values) != len(NAMES):
        raise ValueError(f"{path}: unexpected benchmark layout")
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--pairs", type=int, default=5)
    parser.add_argument("--max-drop-pct", type=float, default=5.0)
    args = parser.parse_args()
    if args.pairs < 3 or not 0 <= args.max_drop_pct < 100:
        parser.error("At least three pairs and a drop limit in [0, 100) required")
    pairs = []
    for index in range(1, args.pairs + 1):
        old, new = (measurements(args.folder / f"{name}-{index}.log")
                    for name in ("base", "optimized"))
        pairs.append([100 * (b / a - 1) for a, b in zip(old, new, strict=True)])
    failed = False
    for name, changes in zip(NAMES, zip(*pairs, strict=True), strict=True):
        median = statistics.median(changes)
        regression = median < -args.max_drop_pct
        failed |= regression
        print(f"{name:18} {median:+7.1f}%  "
              f"[{min(changes):+6.1f}, {max(changes):+6.1f}]"
              + ("  regression" if regression else ""))
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
