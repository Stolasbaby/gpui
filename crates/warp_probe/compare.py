"""Collect paired Release WARP runs and print a Markdown table (Windows)."""

import argparse
import csv
import io
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import time


def probe(exe, deadline):
    env = os.environ.copy()
    env.pop("PROBE_HARDWARE", None)
    result = subprocess.run(
        [exe.resolve(), "measure"], env=env, text=True, capture_output=True,
        timeout=min(55, deadline - time.monotonic()),
    )
    if result.returncode or "Microsoft Basic Render Driver (software: true)" not in result.stderr:
        raise RuntimeError(f"{exe}: {result.returncode}: {result.stderr}")
    rows = list(csv.DictReader(io.StringIO(result.stdout)))
    if len(rows) != 10 or len({row["scene"] for row in rows}) != 10:
        raise ValueError(f"Missing or repeated scene in {exe}")
    for row in rows:
        if row["frames"] != "120" or row["checked"] != "1":
            raise ValueError(f"Incomplete run: {row}")
        for key in ("mcycles_per_frame", "ms_per_frame"):
            value = float(row[key])
            if not math.isfinite(value) or value <= 0:
                raise ValueError(f"Bad counters: {row}")
    return rows


def summarize(rows):
    print("| Scene | M cycles/frame before | After | CPU change | ms/frame before | After |")
    print("|---|---:|---:|---:|---:|---:|")
    for scene in dict.fromkeys(row["scene"] for row in rows):
        def value(build, key):
            return median(float(row[key]) for row in rows if row["scene"] == scene and row["build"] == build)

        a, b = (value(build, "mcycles_per_frame") for build in ("base", "candidate"))
        first, last = (value(build, "ms_per_frame") for build in ("base", "candidate"))
        print(f"| {scene} | {a:.3f} | {b:.3f} | {b / a - 1:+.1%} | {first:.3f} | {last:.3f} |")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("base", type=Path)
    cli.add_argument("candidate", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    if args.base.read_bytes() == args.candidate.read_bytes():
        cli.error("The executables are identical")
    builds = [("base", args.base), ("candidate", args.candidate)]
    rows = []
    deadline = time.monotonic() + 265
    with args.output.open("x", encoding="utf-8", newline="") as out:
        for pair in range(1, 11):
            for build, path in builds if pair <= 5 else reversed(builds):
                results = probe(path, deadline)
                if not rows:
                    scenes = [r["scene"] for r in results]
                    writer = csv.DictWriter(out, fieldnames=["run", "build", *results[0]])
                    writer.writeheader()
                if [r["scene"] for r in results] != scenes:
                    raise ValueError(f"Mismatching scenes in {path}")
                for row in results:
                    sample = dict(run=pair, build=build, **row)
                    writer.writerow(sample)
                    rows.append(sample)
            out.flush()
            print(f"{pair}/10", flush=True)
    summarize(rows)


if __name__ == "__main__":
    main()
