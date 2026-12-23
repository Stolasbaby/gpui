"""Check screenshots from the full and headless partial renderer and make a comparison PNG."""
from pathlib import Path
import csv
from PIL import Image, ImageChops, ImageDraw, ImageFont

root = Path(__file__).resolve().parent
dpi = ('1', '1.25', '1.5', '2')
labels = tuple(f'{scale}x-{tag}' for scale in dpi for tag in
               ('idle', 'enter-first', 'enter', 'enter-fresh', 'leave-first', 'leave', 'leave-fresh'))

def load(tag, case):
    return Image.open(root/tag/(case+'.png')).convert('RGBA')

def different(a, b):
    assert a.size == b.size
    colors = ImageChops.difference(a, b).getcolors(a.width*a.height)
    return sum(n for n, c in colors if c != (0, 0, 0, 0))

rows = []
for rev in ('before', 'after'):
    for mode in ('full', 'partial'):
        tag = f'{rev}-{mode}'
        assert len(list((root/tag).glob('*.png'))) == len(labels)
        for case in labels:
            assert different(load(tag, case), load(rev+'-full', case)) == 0, (tag, case)
        with (root/f'{tag}.csv').open(newline='') as f:
            raw = { (r['scale'], r['direction']): r for r in csv.DictReader(f) }
        assert len(raw) == 8
        for scale in dpi:
            for direction in ('enter', 'leave'):
                case = f'{scale}x-{direction}'
                fresh = load(tag, case+'-fresh')
                assert different(fresh, load('before-full', case+'-fresh')) == 0
                first = different(load(tag, case+'-first'), fresh)
                settled = different(load(tag, case), fresh)
                r = raw[scale, direction]
                assert int(r['first_vs_fresh']) == first and int(r['settled_vs_fresh']) == settled
                assert (settled == 0) == (rev == 'after'), (tag, case, settled)
                rows.append((rev, mode, scale, direction, r['callbacks'], first, settled))

with (root/'pixels.csv').open('w', newline='') as f:
    writer = csv.writer(f)
    writer.writerow(('revision', 'renderer', 'scale', 'direction', 'callbacks', 'first_vs_fresh', 'settled_vs_fresh'))
    writer.writerows(rows)
    for r in rows:
        print(*r)

# Crop the same rectangle on all six panels. The source PNGs remain unmodified.
sample = load('before-full', '2x-enter')
crop = (64, 62, 470, 250)
assert sample.width >= crop[2] and sample.height >= crop[3]
w, h = crop[2] - crop[0], crop[3] - crop[1]
pad, label = 6, 38
plate = Image.new('RGB', (3*w+4*pad, 2*(h+label)+3*pad), '#293340')
pen = ImageDraw.Draw(plate)
try:
    font = ImageFont.truetype('segoeui.ttf', 22)
except OSError:
    font = ImageFont.load_default()
for y, (direction, action) in enumerate((('enter', 'Enter'), ('leave', 'Leave'))):
    for x, (rev, suffix, title) in enumerate((('before', '', 'Before'), ('after', '', 'After'), ('after', '-fresh', 'Fresh'))):
        offset = (pad + x*(w+pad), pad + y*(h+pad+label))
        pen.text((offset[0]+10, offset[1]+6), f'{action} hover: {title}', fill='white', font=font)
        plate.paste(load(rev+'-full', f'2x-{direction}{suffix}').crop(crop), (offset[0], offset[1]+label))
plate.save(root/'comparison.png')
