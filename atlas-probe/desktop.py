"""Run the built-in LoomDesktop scenes with a bounded Windows host comparison."""

import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import re
import statistics
import time

from commit import launch


ROOT = Path("target/atlas/rebase")
LOOM = Path("../Loom-warp")
EXE = (LOOM / "Devkit/desktop/.build/x86_64-unknown-windows-msvc/release/LoomDesktop.exe").resolve()
SCENES = sorted({s for f in (LOOM / "Benchmarks/LoomLayoutBench/Scenes").glob("*.swift")
                 for s in re.findall(r'Scenario\("([\w-]+)"', f.read_text(encoding="utf8"))})
assert len(SCENES) == 34


def parse_pages(log):
    draws = []
    pages = []
    for line in log.decode("utf8", errors="replace").splitlines():
        if line.startswith("Page "):
            _, frame, kind, index, image, dedicated, w, h, size, used, rows, keys, logical_h = line.split()
            assert int(frame) == len(draws) + 1
            pages.append((kind, int(index), image, dedicated, int(w), int(h), int(size),
                          int(used), int(rows), int(keys), int(logical_h)))
        if line.startswith("Draw "):
            _, frame, w, h, adapter = line.split(maxsplit=4)
            assert int(frame) == len(draws) + 1
            draws.append((w, h, adapter, pages))
            pages = []
    assert draws and not pages
    return draws


def invoke(args, scene, build, pair, deadline):
    lib = (ROOT / build).resolve()
    env = os.environ.copy()
    for key in ("PROBE_FRAMES", "PROBE_COMPARE", "PROBE_HARDWARE"):
        env.pop(key, None)
    if args.hardware:
        env["PROBE_HARDWARE"] = "1"
    env["PATH"] = str(lib) + os.pathsep + env["PATH"]
    if args.capture:
        folder = (ROOT / args.references / scene).resolve()
        if args.compare:
            assert folder.is_dir()
            env["PROBE_COMPARE"] = "1"
        else:
            folder.mkdir(parents=True)
        env["PROBE_FRAMES"] = str(folder)
    report = (args.out / f"{scene}-{pair}-{build}.json").resolve()
    result, commit = launch([EXE, "--bench", scene, "--frames", str(args.frames), "--json", report],
                            cwd=lib, env=env, timeout=min(60, deadline - time.monotonic()))
    report.with_suffix(".log").write_bytes(result.stderr)
    errors = (b"mismatch", b"CaptureError", b"Loom text:", b"Loom image:", b"panicked at")
    if result.returncode or any(e in result.stderr for e in errors) or not report.exists():
        raise RuntimeError(f"{scene} exited {result.returncode}: {result.stderr[-1200:]!r}")
    adapters = [line.split(maxsplit=2) for line in result.stderr.decode(errors="replace").splitlines()
                if line.startswith("Adapter ")]
    assert len(adapters) == 1 and adapters[0][1] == ("hardware" if args.hardware else "software"), adapters
    adapter = adapters[0][2]
    data = json.loads(report.read_bytes())
    times = sorted(data["frameMs"])
    assert data["scenario"] == scene and data["frames"] == args.frames == len(times)
    if args.capture:
        draws = parse_pages(result.stderr)
        video = [tuple(map(int, l.split()[1:])) for l in result.stderr.splitlines() if l.startswith(b'Video ')]
        assert [v[0] for v in video] == (list(range(1, len(draws)+1)) if args.hardware else [])
        assert all(d[2] == adapter for d in draws)
        assert result.stderr.count(b"Attempt ") == len(draws)
        for ext in ("bgra", "layout"):
            files = {p.name for p in folder.glob(f"*.{ext}")}
            assert files == {f"{i+1}.{ext}" for i in range(len(draws))}, \
                f"{scene}: {len(files)} reference {ext} files, {len(draws)} draws"
        logical = [(w, h, a, [p[:5] + p[7:] for p in pages]) for w, h, a, pages in draws]
        record = folder / "pages.json"
        if args.compare:
            assert record.read_bytes() == json.dumps(logical).encode(), f"{scene}: page mismatch"
        else:
            record.write_bytes(json.dumps(logical).encode())
        sizes = [sum(p[6] for p in pages) for *_, pages in draws]
        packed = [sum(p[6] for p in pages if p[3] == "false") for *_, pages in draws]
        used = [sum(p[7] for p in pages if p[3] == "false") for *_, pages in draws]
        tiles = [sum(p[9] for p in pages) for *_, pages in draws]
        return dict(scene=scene, build=build, draws=len(draws), adapter=draws[0][2],
                    local_peak=max((v[1] for v in video), default=''),
                    nonlocal_peak=max((v[2] for v in video), default=''),
                    peak_bytes=max(sizes), packed_bytes=max(packed), occupied_bytes=max(used),
                    first_packed=next((n for n in packed if n), 0), last_packed=packed[-1],
                    peak_dedicated=max(a - b for a, b in zip(sizes, packed)),
                    subpixel=max(sum(p[6] for p in pages if p[0] == 'Subpixel') for *_, pages in draws),
                    polychrome=max(sum(p[6] for p in pages if p[0] == 'Polychrome') for *_, pages in draws),
                    peak_keys=max(tiles), peak_pages=max(len(d[3]) for d in draws))
    metrics = dict(mcycles=data["megaCycles"] / args.frames, cpu_ms=data["processMs"] / args.frames,
                   p95_ms=times[math.ceil(len(times) * 0.95) - 1], wall_ms=data["wallMs"],
                   peak_mib=data["peakMegabytes"], commit_mib=commit / 2**20)
    assert all(math.isfinite(v) and v > 0 for v in metrics.values())
    return dict(scene=scene, build=build, run=pair, frames=args.frames, adapter=adapter, **metrics)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("batch")
    cli.add_argument("scenes", nargs="*")
    cli.add_argument("--frames", type=int, default=120)
    cli.add_argument("--pairs", type=int, default=4)
    cli.add_argument("--capture", help="Name of a host built with bench-support")
    cli.add_argument("--references", default="reference")
    cli.add_argument("--compare", action="store_true")
    cli.add_argument("--hardware", action="store_true")
    cli.add_argument("--hosts", nargs=2, default=("before", "after"))
    args = cli.parse_args()
    if min(args.frames, args.pairs) < 1:
        cli.error('Need at least one frame and one pair')
    scenes = args.scenes or SCENES
    assert set(scenes) <= set(SCENES) and len(scenes) == len(set(scenes))
    assert not args.compare or args.capture
    assert EXE.exists() and not EXE.with_name("loom_gpui.dll").exists()
    builds = [args.capture] if args.capture else args.hosts
    hashes = set()
    for build in builds:
        digest = hashlib.sha256((ROOT / build / "loom_gpui.dll").read_bytes()).hexdigest()
        print(build, digest, flush=True)
        hashes.add(digest)
    assert len(hashes) == len(builds)
    args.out = ROOT / args.batch
    args.out.mkdir(parents=True)
    deadline = time.monotonic() + 270
    with (args.out / "results.csv").open("x", newline="", encoding="utf8") as f:
        writer = None
        for scene in scenes:
            samples = {b: [] for b in builds}
            for pair in range(1, 2 if args.capture else args.pairs + 1):
                for build in builds if pair % 2 else reversed(builds):
                    row = invoke(args, scene, build, pair, deadline)
                    if writer is None:
                        writer = csv.DictWriter(f, fieldnames=list(row))
                        writer.writeheader()
                    writer.writerow(row)
                    f.flush()
                    if args.capture:
                        print(scene, row["draws"], "draws, peak/packed/occupied KiB:",
                              *(round(row[k] / 1024) for k in ("peak_bytes", "packed_bytes", "occupied_bytes")), flush=True)
                    else:
                        samples[build].append(row)
            if not args.capture:
                def change(metric):
                    a, b = (statistics.median(r[metric] for r in samples[build]) for build in builds)
                    return f"{a:.2f} -> {b:.2f} MiB ({b/a - 1:+.2%})"
                print(f"{scene}: commit {change('commit_mib')}, working set {change('peak_mib')}", flush=True)


if __name__ == "__main__":
    main()
