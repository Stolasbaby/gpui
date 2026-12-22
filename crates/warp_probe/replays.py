"""Validate matched WARP logs and export per-draw measurements."""

import argparse
import csv
from pathlib import Path


def collect(folder):
    with (folder / "verify.csv").open(encoding="utf-8", newline="") as f:
        scenes = list(csv.DictReader(f))
    for row in scenes:
        scene = row["scene"]
        log = (folder / f"{scene}-1-verify.log").read_bytes()
        assert b"mismatch" not in log
        draws = 0
        batches = []
        active = 0
        for line in log.splitlines():
            if line.startswith(b"WARP replay: "):
                batches.append(line.decode().split()[2:])
            if not line.startswith(b"WARP matched: "):
                continue
            draws += 1
            if not batches:
                continue  # Unchanged back buffer, render_region did not run.
            active += 1
            assert len(batches) == 8 and all(b[:3] == batches[0][:3] for b in batches)
            for i, batch in enumerate(batches):
                area, sparse, quads, pair, shader, frames, cycles, ns = batch
                assert int(pair) == i // 2 + 1 and int(frames) == 4
                assert shader == ("base" if i % 4 in (0, 3) else "candidate")
                assert int(area) > 0 and int(cycles) > 0 and int(ns) > 0
                yield dict(scene=scene, draw=draws, bounds_area=area, sparse=sparse, quads=quads,
                           run=pair, build=shader, frames=frames, cycles=cycles, wall_ns=ns)
            batches.clear()
        assert draws == int(row["matched"]) and active > 0 and not batches
        print(f"{scene}: {active} nonempty updates, {draws} verified window buffers")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    folder = parser.parse_args().folder
    rows = list(collect(folder))
    with (folder / "replay.csv").open("x", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
