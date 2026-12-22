"""Collect hardware D3D11 timestamp and pipeline queries on Windows."""

import argparse
import csv
import io
import os
from pathlib import Path
from statistics import median
import subprocess
import time


def run(exe, deadline):
    result = subprocess.run(
        [exe.resolve(), "gpu"], check=True, text=True, capture_output=True,
        env=dict(os.environ, PROBE_HARDWARE="1"), timeout=min(55, deadline - time.monotonic()),
    )
    if "(software: false)" not in result.stderr:
        raise RuntimeError(result.stderr)
    rows = list(csv.DictReader(io.StringIO(result.stdout)))
    assert len(rows) == len({r['scene'] for r in rows}) == 10
    for r in rows:
        assert int(r['frames']) == 600
        assert 0 < float(r['gpu_median_us']) <= float(r['gpu_p95_us'])
        assert float(r['fragments_per_frame']) > 0
    return rows


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("base", type=Path)
    cli.add_argument("candidate", type=Path)
    cli.add_argument("out", type=Path)
    args = cli.parse_args()
    assert args.base.read_bytes() != args.candidate.read_bytes()
    builds = [("base", args.base), ("candidate", args.candidate)]
    deadline = time.monotonic() + 265
    samples = []
    with args.out.open('x', encoding='utf8', newline='') as out:
        for pair in range(1, 11):
            for build, exe in builds if pair % 2 else reversed(builds):
                rows = run(exe, deadline)
                if not samples:
                    scenes = [r['scene'] for r in rows]
                    writer = csv.DictWriter(out, fieldnames=['run', 'build', *rows[0]])
                    writer.writeheader()
                assert scenes == [r['scene'] for r in rows]
                for row in rows:
                    sample = dict(run=pair, build=build, **row)
                    samples.append(sample)
                    writer.writerow(sample)
            out.flush()
    for scene in scenes:
        def med(build, key):
            return median(float(r[key]) for r in samples if r['build'] == build and r['scene'] == scene)

        print(scene)
        for key in ('gpu_median_us', 'gpu_p95_us', 'vertices_per_frame', 'fragments_per_frame'):
            a, b = (med(build, key) for build, _ in builds)
            print(f'  {key}: {a:.2f} -> {b:.2f} ({b/a - 1:+.1%})')


if __name__ == '__main__':
    main()
