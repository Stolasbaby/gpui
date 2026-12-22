"""Run an identical Release LoomDesktop.exe against the two Windows hosts."""

import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time


def run(args, build, scene, pair, deadline):
    lib = args.hosts.resolve() / f"desktop-{build}"
    env = os.environ.copy()
    env.pop("PROBE_HARDWARE", None)
    env.pop("PROBE_COMPARE_FULL", None)
    if args.verify:
        env["PROBE_COMPARE_FULL"] = "1"
    env["PATH"] = str(lib) + os.pathsep + env["PATH"]
    report = (args.out / f"{scene}-{pair}-{build}.json").resolve()
    if report.exists():
        raise ValueError(f"Report already exists: {report}")
    process = subprocess.run(
        [args.exe.resolve(), "--bench", scene, "--frames", str(args.frames), "--json", report],
        cwd=lib,
        env=env,
        stderr=subprocess.PIPE,
        timeout=min(60, deadline - time.monotonic()),
    )
    if process.returncode or b"WARP mismatch" in process.stderr:
        raise RuntimeError(f"{scene} exited {process.returncode}: {process.stderr[-2000:]!r}")
    data = json.loads(report.read_bytes())
    times = sorted(data["frameMs"])
    if data["scenario"] != scene or data["frames"] != args.frames or len(times) != args.frames:
        raise ValueError(f"Incomplete run: {report}")
    if args.verify:
        lines = [line for line in process.stderr.splitlines() if line.startswith(b"WARP matched:")]
        if not lines or any(b"Microsoft Basic Render Driver" not in line for line in lines):
            raise ValueError(f"Missing WARP verification: {process.stderr[-300:]!r}")
        report.with_suffix(".log").write_bytes(process.stderr)
        return dict(scene=scene, frames=args.frames, matched=len(lines))
    metrics = {
        "mcycles_per_frame": data["megaCycles"] / args.frames,
        "cpu_ms_per_frame": data["processMs"] / args.frames,
        "layout_p95_ms": times[math.ceil(len(times) * 0.95) - 1],
        "peak_mib": data["peakMegabytes"],
        "wall_ms": data["wallMs"],
    }
    if not all(math.isfinite(v) and v > 0 for v in metrics.values()):
        raise ValueError(f"Bad counters: {report}")
    return dict(run=pair, build=build, scene=scene, frames=args.frames, **metrics)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("exe", type=Path)
    cli.add_argument("out", type=Path)
    cli.add_argument("scenes", nargs="+")
    cli.add_argument("--hosts", type=Path, default=Path("target"))
    cli.add_argument("--frames", type=int, default=120)
    cli.add_argument("--pairs", type=int, default=4)
    cli.add_argument("--verify", action="store_true", help="Check rendered pixels instead of timing")
    args = cli.parse_args()
    if args.exe.with_name("loom_gpui.dll").exists():
        cli.error("An adjacent loom_gpui.dll would shadow both hosts")
    builds = ("verify",) if args.verify else ("base", "candidate")
    digests = set()
    for build in builds:
        dll = args.hosts / f"desktop-{build}" / "loom_gpui.dll"
        digest = hashlib.sha256(dll.read_bytes()).hexdigest()
        print(dll, digest, flush=True)
        digests.add(digest)
    if len(digests) != len(builds):
        cli.error("The hosts are identical")
    args.out.mkdir(parents=True, exist_ok=True)
    deadline = time.monotonic() + 270
    if args.verify:
        with (args.out / "verify.csv").open("x", newline="", encoding="utf-8") as out:
            writer = csv.DictWriter(out, fieldnames=["scene", "frames", "matched"])
            writer.writeheader()
            for scene in args.scenes:
                row = run(args, "verify", scene, 1, deadline)
                writer.writerow(row)
                out.flush()
                print(scene, row["matched"], "frames matched", flush=True)
        return
    with (args.out / "desktop.csv").open("x", newline="", encoding="utf-8") as out:
        writer = None
        for scene in args.scenes:
            samples = {b: [] for b in builds}
            for pair in range(1, args.pairs + 1):
                for build in builds if pair % 2 else reversed(builds):
                    row = run(args, build, scene, pair, deadline)
                    samples[build].append(row["mcycles_per_frame"])
                    if writer is None:
                        writer = csv.DictWriter(out, fieldnames=list(row))
                        writer.writeheader()
                    writer.writerow(row)
                    out.flush()
            a, b = (statistics.median(samples[build]) for build in builds)
            print(f"{scene}: {a:.3f} -> {b:.3f} M cycles/frame ({b / a - 1:+.1%})", flush=True)


if __name__ == "__main__":
    main()
