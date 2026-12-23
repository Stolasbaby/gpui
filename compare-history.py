from PIL import Image, ImageDraw, ImageFont
from pathlib import Path

base = Path(__file__).resolve().parent
font = base.parent / 'assets/fonts/ibm-plex-sans/IBMPlexSans-SemiBold.ttf'
header = ImageFont.truetype(str(font), 25)
tiles = [('start', 'After prepending'), ('before', 'Before: scroll up 85 px'), ('after', 'After: scroll up 85 px')]
images = [Image.open(base / f'history-{file}.png').convert('RGB') for file, _ in tiles]
w, h = images[0].size
for tile, im, expected in zip(tiles, images, [[0,70,150], [0,80,160], [0,100,160]]):
    changes = [0] + [y for y in range(1, h) if im.getpixel((3, y)) != im.getpixel((3, y-1))]
    assert changes == expected, (tile, changes)
assert images[0].getpixel((3, 0)) == images[2].getpixel((3, 160))
assert images[0].getpixel((3, 0)) not in {images[1].getpixel((3, y)) for y in range(h)}
page = Image.new('RGB', (3 * w + 96, h + 96), 'white')
draw = ImageDraw.Draw(page)
for i, (im, (_, title)) in enumerate(zip(images, tiles)):
    x = 24 + i * (w + 24)
    draw.text((x, 18), title, font=header, fill='#19253b')
    draw.rectangle((x-1, 63, x+w, 64+h), outline='#abb6c6')
    page.paste(im, (x, 64))
page.save(base / 'list-anchor-comparison.png')
