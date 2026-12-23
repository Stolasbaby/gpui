"""Verify the paired data, then print the same medians and changes as in the report."""

import argparse
from collections import defaultdict
import csv
import math
from pathlib import Path
from statistics import geometric_mean, median


def read(path):
    with path.open(newline='', encoding='utf8') as f:
        return list(csv.DictReader(f))


def save(name, rows):
    with Path(name).open('x', newline='', encoding='utf8') as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def compare(rows, columns, builds, *, stress=False):
    groups = defaultdict(lambda: defaultdict(list))
    for row in rows:
        group = row['case'] + '-' + row['mode'] if stress else row['scene']
        groups[group][row['build']].append(row)
    assert len({r['adapter'] for r in rows}) == 1
    if stress:
        assert len(groups) == 24
        rounds = max(int(r['round']) for r in rows)
    else:
        assert len({r['frames'] for r in rows}) == 1
    result = []
    for group, records in groups.items():
        assert set(records) == set(builds)
        pair = 'pair' if stress else 'run'
        order = ['count', 'misses', 'pages', 'pair', 'round'] if stress else ['frames', 'run']
        a, b = [records[build] for build in builds]
        assert [[r[k] for k in order] for r in a] == [[r[k] for k in order] for r in b]
        pairs = sorted({int(r[pair]) for r in a})
        assert pairs == list(range(1, len(pairs)+1))
        if stress:
            assert [(int(r['pair']), int(r['round'])) for r in a] == [
                (p, i) for p in pairs for i in range(1, rounds+1)]
        else:
            assert [int(r['run']) for r in a] == pairs
        for p in pairs:
            ordered = [r['build'] for r in rows if int(r[pair]) == p and
                       (r['case'] + '-' + r['mode'] if stress else r['scene']) == group]
            sequence = builds if p % 2 else builds[::-1]
            assert ordered == [build for build in sequence for _ in range(rounds if stress else 1)]
        stats = dict(case=group, pairs=len(pairs))
        for key in columns:
            def by_pair(items):
                return [median(float(r[key]) for r in items if int(r[pair]) == p) for p in pairs]
            x, y = by_pair(a), by_pair(b)
            assert all(math.isfinite(n) and n > 0 for n in x+y)
            stats[key] = (median(x), median(y), sum(i > j for i, j in zip(x, y)))
        result.append(stats)
    print('case / first metric before and after, pairs lower /', ', '.join(columns))
    for r in result:
        x, y, n = r[columns[0]]
        print(f"{r['case']:24} {x:9.3f} -> {y:9.3f} {n:2}/{r['pairs']}",
              *(f'{r[k][1]/r[k][0]-1:+7.2%}' for k in columns))
    if not stress:
        print('geomean:', *(f'{geometric_mean(r[k][1]/r[k][0] for r in result)-1:+.3%}' for k in columns))
        for k in columns:
            print(k, 'median difference', round(median(r[k][1]-r[k][0] for r in result), 3),
                  'lower scenes', sum(r[k][1] < r[k][0] for r in result), '/', len(result),
                  'lower pairs', sum(r[k][2] for r in result), '/', len(rows)//2)


def independent(path, a, b):
    streams = defaultdict(lambda: defaultdict(list))
    for row in read(path):
        stream = streams[row['scene']][row['build']]
        assert int(row['run']) == len(stream) + 1 and int(row['draws']) > 0
        stream.append(row)
    assert streams.keys() == a.keys() == b.keys()
    different = []
    for scene, records in streams.items():
        assert set(records) == {'before', 'after'}
        def sequence(build):
            rows = records[build]
            source = a if build == 'before' else b
            assert sum(int(r['draws']) for r in rows) == int(source[scene]['draws'])
            return [(r['bgra'], r['layout'], r['logical']) for r in rows]
        x, y = sequence('before'), sequence('after')
        if x != y:
            different.append(scene)
            print(scene, 'different ordered streams:', len(x), len(y))
    print(len(streams)-len(different), '/', len(streams), 'complete sequences matched')


def captures(rows, streams, separate=None):
    for adapter in sorted({r['adapter'] for r in rows}):
        group = [r for r in rows if r['adapter'] == adapter]
        before, after = 'snapshot-before', 'snapshot-after'
        a, b = [{r['scene']: r for r in group if r['build'] == build} for build in (before, after)]
        assert a.keys() == b.keys() and len(a) * 2 == len(group)
        use_separate = separate if group[0]['local_peak'] else None
        if use_separate:
            independent(use_separate, a, b)
        elif streams:
            frames = read(streams / ('frames-warp.csv' if not group[0]['local_peak'] else 'frames-gpu.csv'))
            assert {r['scene'] for r in frames} == a.keys()
            print(len(frames), 'ordered runs')
        for scene in a:
            for field in ('peak_keys', 'peak_pages', 'occupied_bytes', 'peak_dedicated'):
                assert a[scene][field] == b[scene][field]
            if use_separate:
                continue
            if streams:
                stream = [r for r in frames if r['scene'] == scene]
                assert [int(r['run']) for r in stream] == list(range(1, len(stream)+1))
                for records, field in [(a, 'before'), (b, 'after')]:
                    assert all(int(r[field]) > 0 for r in stream)
                    assert sum(int(r[field]) for r in stream) == int(records[scene]['draws'])
            else:
                assert a[scene]['draws'] == b[scene]['draws'], 'Supply --streams for varying repeat counts'
        print(adapter, len(a), 'scenes, draws:', sum(int(r['draws']) for r in a.values()),
              '->', sum(int(r['draws']) for r in b.values()))
        for key in ('peak_bytes', 'local_peak', 'nonlocal_peak'):
            if not group[0][key]:
                continue
            pairs = [(int(a[s][key])/2**20, int(b[s][key])/2**20) for s in a]
            print(key, 'median change (MiB)', median(y-x for x,y in pairs),
                  'lower', sum(y < x for x,y in pairs), 'equal', sum(y == x for x,y in pairs),
                  'geomean', f'{geometric_mean(y/x for x,y in pairs)-1:+.2%}')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('files', type=Path, nargs='+')
    cli.add_argument('--save')
    cli.add_argument('--streams', type=Path, help='Directory containing frames-{warp,gpu}.csv')
    cli.add_argument('--independent-gpu', type=Path, help='Both unaligned GPU streams, including mismatches')
    args = cli.parse_args()
    data = [r for f in args.files for r in read(f)]
    if 'mode' in data[0]:
        builds = ['stress-before', next(r['build'] for r in data if r['build'] != 'stress-before')]
        compare(data, ['upload_ns', 'cycles', 'drained_ns'], builds, stress=True)
    elif 'draws' in data[0]:
        captures(data, args.streams, args.independent_gpu)
    else:
        compare(data, ['commit_mib', 'peak_mib', 'mcycles', 'cpu_ms', 'p95_ms', 'wall_ms'], ['before', 'after'])
    if args.save:
        save(args.save, data)
