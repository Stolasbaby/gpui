"""Compare independently recorded draw streams, retaining counts of repeated draws."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

from results import save


def frames(folder):
    pages = json.loads((folder / 'pages.json').read_bytes())
    for extension in ('bgra', 'layout'):
        assert {f.name for f in folder.glob('*.' + extension)} == {
            f'{i}.{extension}' for i in range(1, len(pages) + 1)
        }
    for i, page in enumerate(pages, 1):
        width, height, adapter, _ = page
        pixels = (folder / f'{i}.bgra').read_bytes()
        layout = (folder / f'{i}.layout').read_bytes()
        assert adapter and layout and len(pixels) == int(width) * int(height) * 4
        yield pixels, layout, json.dumps(page).encode()


def runs(folder):
    previous = None
    count = 0
    for frame in frames(folder):
        if previous is not None and previous != frame:
            yield previous, count
            count = 0
        previous = frame
        count += 1
    assert count
    yield previous, count


def compare(before, after):
    scenes = sorted(p.name for p in before.iterdir() if p.is_dir())
    assert scenes and scenes == sorted(p.name for p in after.iterdir() if p.is_dir())
    for scene in scenes:
        streams = [runs(root / scene) for root in [before, after]]
        for step, ((a, x), (b, y)) in enumerate(zip(*streams, strict=True), 1):
            for field, left, right in zip(('BGRA', 'layout', 'pages'), a, b):
                assert left == right, f'{scene}, run {step}: {field} differs'
            if x != y:
                print(f'{scene}, run {step}: {x} -> {y} identical draws')
            yield dict(scene=scene, run=step, before=x, after=y,
                       bgra=sha256(a[0]).hexdigest(), layout=sha256(a[1]).hexdigest(),
                       logical=sha256(a[2]).hexdigest())


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('before', type=Path)
    cli.add_argument('after', type=Path)
    cli.add_argument('--save')
    args = cli.parse_args()
    rows = list(compare(args.before, args.after))
    print(len({r['scene'] for r in rows}), 'scenes,', len(rows), 'matching runs, draws:',
          sum(r['before'] for r in rows), '->', sum(r['after'] for r in rows))
    if args.save:
        save(args.save, rows)
