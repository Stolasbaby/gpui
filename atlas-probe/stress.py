"""Paired cold uploads and refills on the same adapter, fresh processes in alternating order."""

import argparse
import csv
import hashlib
import io
import os
from pathlib import Path
import statistics
import subprocess
import time

root = Path('target/atlas/rebase')
cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument('batch')
cli.add_argument('--hosts', nargs=2, default=['stress-before', 'stress-after'])
cli.add_argument('--rounds', type=int, default=20)
cli.add_argument('--pairs', type=int, default=8)
cli.add_argument('--hardware', action='store_true')
args = cli.parse_args()
if min(args.pairs, args.rounds) < 1:
    cli.error('Need at least one pair and one round')
env = os.environ.copy()
for key in ('PROBE_FRAMES', 'PROBE_COMPARE', 'PROBE_HARDWARE'):
    env.pop(key, None)
if args.hardware:
    env['PROBE_HARDWARE'] = '1'
hosts = {k: root / k / 'atlas_pages.exe' for k in args.hosts}
hashes = {k: hashlib.sha256(f.read_bytes()).hexdigest() for k, f in hosts.items()}
assert len(set(hashes.values())) == 2
print(hashes, flush=True)
deadline = time.monotonic() + 270
writer = None
reference = None
results = {}
with (root / f'{args.batch}.csv').open('x', newline='') as f:
    for pair in range(1, args.pairs + 1):
        for build in args.hosts if pair % 2 else reversed(args.hosts):
            run = subprocess.run([hosts[build], str(args.rounds)], env=env, text=True,
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                 timeout=min(80, deadline - time.monotonic()))
            if run.returncode:
                raise RuntimeError(run.stderr[-800:])
            label, kind, adapter = run.stderr.strip().split(maxsplit=2)
            assert label == 'Adapter' and kind == ('hardware' if args.hardware else 'software')
            rows = list(csv.DictReader(io.StringIO(run.stdout)))
            assert len(rows) == 24 * args.rounds
            work = [(adapter, *(r[k] for k in ('case', 'mode', 'round', 'count', 'pages', 'misses'))) for r in rows]
            if reference is None:
                reference = work
            assert reference == work
            for r in rows:
                row = dict(build=build, adapter=adapter, pair=pair, **r)
                if writer is None:
                    writer = csv.DictWriter(f, fieldnames=list(row))
                    writer.writeheader()
                writer.writerow(row)
                results.setdefault((r['case'], r['mode']), {}).setdefault(build, []).append(row)
            f.flush()
print('Median of per-process medians:')
for case, data in results.items():
    def change(metric):
        a, b = (statistics.median(statistics.median(float(r[metric]) for r in data[h] if r['pair'] == p)
                                  for p in range(1, args.pairs + 1)) for h in args.hosts)
        label = 'kcycles' if metric == 'cycles' else metric.replace('_ns', '_us')
        return f'{label} {a/1000:.1f}->{b/1000:.1f} ({b/a-1:+.1%})'
    print(*case, change('cycles'), change('upload_ns'), change('drained_ns'))
