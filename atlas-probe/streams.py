"""Report each capture independently, including every divergent run."""

from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from frames import runs
from results import save


def records(before, after):
    scenes = sorted(p.name for p in before.iterdir() if p.is_dir())
    assert scenes and scenes == sorted(p.name for p in after.iterdir() if p.is_dir())
    for scene in scenes:
        streams = []
        for build, root in [('before', before), ('after', after)]:
            stream = []
            for index, (raw, count) in enumerate(runs(root / scene), 1):
                bgra, layout, logical = (sha256(field).hexdigest() for field in raw)
                stream.append((bgra, layout, logical))
                yield dict(scene=scene, build=build, run=index, draws=count,
                           bgra=bgra, layout=layout, logical=logical)
            streams.append(stream)
        if streams[0] != streams[1]:
            print(scene, 'different ordered streams:', *(len(s) for s in streams))


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('before', type=Path)
    cli.add_argument('after', type=Path)
    cli.add_argument('--save', required=True)
    args = cli.parse_args()
    save(args.save, list(records(args.before, args.after)))
