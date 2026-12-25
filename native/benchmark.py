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


def measure(paths, profile, exe, scroll):
    args = [exe, "--bench", *paths]
    start = time.perf_counter_ns()
    env = {**os.environ, "MTE_CHECK_PALETTE":"1", "MTE_CHECK_TABS":"1", "LOCALAPPDATA": str(profile)}
    if scroll:
        env["MTE_SCROLL_CHECK"]="1"
    result = subprocess.run(args, capture_output=True, timeout=90, env=env)
    total = (time.perf_counter_ns() - start) // 1000
    if result.returncode:
        raise RuntimeError((result.returncode, result.stderr.decode(errors="replace")))
    output = result.stdout.decode().strip().splitlines()
    row = dict(zip(FIELDS, output[0].split(","), strict=True))
    if scroll:
        if len(output) != 2 or not output[1].startswith("scroll_us="):
            raise RuntimeError("Missing scroll metrics")
        row["scroll_us"] = int(output[1].split("=")[1])
    row["process_us"] = total
    row["colors"] = sum(int(x) > 0 for x in result.stderr.decode().strip().split(","))
    return row


def main():
    p = argparse.ArgumentParser()
    p.add_argument("extra", nargs="*", type=Path)
    p.add_argument("--runs", type=int, default=5)
    p.add_argument("--exe", type=Path, default=EXE)
    p.add_argument("--stress",action="store_true",help="Also open 50 and 100 MiB documents and 50 separate tabs")
    p.add_argument("--scroll", action="store_true", help="Time five jumps and repaints after first paint (0.6.0+)")
    args = p.parse_args()
    if args.runs < 1:
        p.error("--runs must be positive")
    writer = csv.DictWriter(sys.stdout, fieldnames=["file", "run", *FIELDS, "process_us", "colors"] + (["scroll_us"] if args.scroll else []), lineterminator="\n")
    writer.writeheader()
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src = "def example(x):\n    # café\n    return x + 12\n".encode()
        cases = [("empty", [])]
        for name, repeats in [("sample.py", 12000), ("large.py", 182362), ("ten.py", 227952)]:
            path = base / name
            path.write_bytes(src * repeats)
            cases.append((name, [path]))
        if args.stress:
            for mb in [50, 100]:
                path = base / f"{mb}MiB.py"
                with path.open("wb") as out:
                    block = src * 16384
                    for _ in range((mb*1024*1024)//len(block)):
                        out.write(block)
                    out.write(src*((mb*1024*1024-out.tell()+len(src)-1)//len(src)))
                cases.append((path.name,[path]))
            tabs = [base / f"tab{i}.py" for i in range(50)]
            for path in tabs:
                path.write_bytes(src*100)
            cases.append(("50tabs",tabs))
        for name, paths in cases + [(x.name,[x]) for x in args.extra]:
            rows = []
            for i in range(args.runs):
                r = measure(paths, base / "Profile", args.exe, args.scroll)
                writer.writerow(dict(file=name, run=i+1, **r))
                if paths and paths[-1].parent == base:
                    if r["colors"] != 3 or int(r["bytes"]) != paths[-1].stat().st_size or r["first_style"] != "5" or int(r["end_styled"]) <= 0:
                        raise RuntimeError(f"Missing Python text or style in {name}")
                if r["focus"] != "true":
                    raise RuntimeError("Keyboard focus check failed")
                rows.append(r)
            metrics = ["paint_us", "open_us", "working_set", "private_bytes", "process_us"]
            if args.scroll:
                metrics.append("scroll_us")
            medians = {key: statistics.median(int(r[key]) for r in rows) for key in metrics}
            print(name, medians, file=sys.stderr)


if __name__ == "__main__":
    main()
