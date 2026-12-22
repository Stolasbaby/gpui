"""Summarize the checked-in Windows measurements. Requires only Python 3.8+."""

import csv
from pathlib import Path
from statistics import geometric_mean, median


def read(filename):
    with Path(__file__).with_name(filename).open(encoding="utf-8", newline="") as data:
        return list(csv.DictReader(data))


def paired(filename, cases, pairs, frames, metrics):
    rows = read(filename)
    scenes = list(dict.fromkeys(r["scene"] for r in rows))
    assert len(scenes) == cases and len(rows) == cases * pairs * 2
    assert all(int(r["frames"]) == frames for r in rows)
    print(f"\n{filename}: {len(rows)} runs, {len(rows) * frames:,} frames")
    ratios = {key: [] for key in metrics}
    for scene in scenes:
        samples = [r for r in rows if r["scene"] == scene]
        if "vertices_per_frame" in samples[0]:
            assert len({r["vertices_per_frame"] for r in samples}) == 1
        if "checked" in samples[0]:
            assert all(r["checked"] == "1" for r in samples)
        sides = [[r for r in samples if r["build"] == build] for build in ("base", "candidate")]
        for side in sides:
            assert [int(r["run"]) for r in side] == list(range(1, pairs + 1))
        print(scene)
        for key in metrics:
            before, after = ([float(r[key]) for r in side] for side in sides)
            a, b = median(before), median(after)
            ratios[key].append(b / a)
            lower = sum(y < x for x, y in zip(before, after))
            print(f"  {key:22} {a:.4f} -> {b:.4f} ({b/a - 1:+.2%}); {lower}/{pairs} lower")
    if filename == "desktop.csv":
        for key, values in ratios.items():
            print(f"  geometric mean {key}: {geometric_mean(values) - 1:+.3%}")
    return set(scenes)


def verify(scenes):
    software = read("verify.csv")
    hardware = read("hardware.csv")
    assert {r["scene"] for r in software} == {r["scene"] for r in hardware} == scenes
    assert len(software) == len(scenes)
    print(f"\nVerified draws: {sum(int(r['matched']) for r in software)} WARP, {len(hardware)} hardware")
    totals = []
    for scene in sorted(scenes):
        draws = [r for r in hardware if r["scene"] == scene]
        assert [int(r["draw"]) for r in draws] == list(range(1, len(draws) + 1))
        totals.append([sum(int(r[key]) for r in draws) for key in ("base_fragments", "candidate_fragments")])
    a, b = map(sum, zip(*totals))
    lower = sum(y < x for x, y in totals)
    same = sum(y == x for x, y in totals)
    print(f"Pixel shader invocations: {a:,} -> {b:,} ({b/a - 1:+.2%})")
    print(f"Scenarios: {lower} lower, {same} unchanged, {len(scenes) - lower - same} higher")


def replays():
    rows = read("replay.csv")
    print(f"\nReplays: {sum(int(r['frames']) for r in rows):,} timed redraws")
    for scene in dict.fromkeys(r["scene"] for r in rows):
        draws = {}
        for row in rows:
            if row["scene"] == scene:
                draws.setdefault(row["draw"], []).append(row)
        print(scene, len(draws), "nonempty updates")
        for metric in ("cycles", "wall_ns"):
            sides = []
            for build in ("base", "candidate"):
                costs = []
                for batches in draws.values():
                    side = [r for r in batches if r["build"] == build]
                    assert [int(r["run"]) for r in side] == [1, 2, 3, 4]
                    costs.append(median(int(r[metric]) / int(r["frames"]) for r in side))
                sides.append(costs)
            a, b = (sum(costs) / len(costs) for costs in sides)
            lower = sum(y < x for x, y in zip(*sides))
            print(f"  {metric}/draw: {a:.0f} -> {b:.0f} ({b/a - 1:+.2%}); {lower}/{len(draws)} lower")


if __name__ == "__main__":
    warp = paired("windows-warp.csv", 10, 10, 120, ("mcycles_per_frame", "ms_per_frame"))
    gpu = paired("windows-gpu.csv", 10, 10, 600, ("gpu_median_us", "gpu_p95_us", "fragments_per_frame"))
    assert warp == gpu
    metrics = ("mcycles_per_frame", "cpu_ms_per_frame", "layout_p95_ms", "wall_ms", "peak_mib")
    initial = paired("desktop.csv", 34, 4, 120, metrics)
    recheck = paired("desktop-recheck.csv", 9, 10, 120, metrics)
    switch = paired("desktop-switch.csv", 2, 20, 120, metrics)
    assert switch < recheck < initial
    verify(initial)
    replays()
