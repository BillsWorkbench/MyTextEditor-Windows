"""Exercise the unmodified Release executable in separate processes, with real windows."""
import argparse
import os
import csv
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

EXE = Path(__file__).resolve().parent / "target/release/mytexteditor-native.exe"
FIELDS = "paint_us open_us bytes end_styled first_style working_set private_bytes focus".split()


def measure(path, profile):
    args = [EXE, "--bench"] + ([path] if path else [])
    start = time.perf_counter_ns()
    result = subprocess.run(args, capture_output=True, timeout=30, env={**os.environ, "MTE_CHECK_PALETTE":"1", "LOCALAPPDATA": str(profile)})
    total = (time.perf_counter_ns() - start) // 1000
    if result.returncode:
        raise RuntimeError((result.returncode, result.stderr.decode(errors="replace")))
    row = dict(zip(FIELDS, result.stdout.decode().strip().split(","), strict=True))
    row["process_us"] = total
    row["colors"] = sum(int(x) > 0 for x in result.stderr.decode().strip().split(","))
    return row


def main():
    p = argparse.ArgumentParser()
    p.add_argument("extra", nargs="*", type=Path)
    p.add_argument("--runs", type=int, default=5)
    args = p.parse_args()
    if args.runs < 1:
        p.error("--runs must be positive")
    writer = csv.DictWriter(sys.stdout, fieldnames=["file", "run", *FIELDS, "process_us", "colors"], lineterminator="\n")
    writer.writeheader()
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src = "def example(x):\n    # café\n    return x + 12\n".encode()
        cases = [None]
        for name, repeats in [("sample.py", 12000), ("large.py", 182362), ("ten.py", 227952)]:
            path = base / name
            path.write_bytes(src * repeats)
            cases.append(path)
        for path in cases + args.extra:
            name = path.name if path else "empty"
            rows = []
            for i in range(args.runs):
                r = measure(path, base / "Profile")
                writer.writerow(dict(file=name, run=i+1, **r))
                if path in cases and path:
                    if r["colors"] != 3 or int(r["bytes"]) != path.stat().st_size or r["first_style"] != "5" or int(r["end_styled"]) <= 0:
                        raise RuntimeError(f"Missing Python text or style in {name}")
                if r["focus"] != "true":
                    raise RuntimeError("Keyboard focus check failed")
                rows.append(r)
            medians = [statistics.median(int(r[key]) for r in rows) for key in
                       ("paint_us", "open_us", "working_set", "private_bytes", "process_us")]
            print(name, medians, file=sys.stderr)


if __name__ == "__main__":
    main()
