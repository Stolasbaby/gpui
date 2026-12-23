"""Put exactly the PR atlas implementation under the same probe as the baseline."""

from pathlib import Path
import subprocess
import sys


def git(*args):
    return subprocess.check_output(['git', *args]).decode('utf8').strip()


def inject(source):
    anchor = 'use etagere::AtlasAllocator;'
    assert source.count(anchor) == 1
    return source.replace(anchor, anchor + '\n#[cfg(feature = "bench-support")]\n'
                          'include!("../../../atlas-probe/pages.rs");')


candidate = git('rev-parse', '--verify', sys.argv[1] + '^{commit}')
base = git('rev-parse', candidate + '^')
assert base == 'a69089a7169119c541097d4c38e9852a97ee40b9'
atlas = Path('crates/gpui_renderer_d3d11/src/directx_atlas.rs')
assert atlas.read_text(encoding='utf8').strip() == inject(git('show', f'{base}:{atlas.as_posix()}'))
pages = Path('atlas-probe/pages.rs')
probe = pages.read_text(encoding='utf8')
old = 'page.view[0].as_ref().expect("missing atlas SRV")'
assert probe.count(old) == 1
production = git('show', f'{candidate}:{atlas.as_posix()}')
atlas.write_text(inject(production) + '\n', encoding='utf8')
pages.write_text(probe.replace(old, '&page.backing.view'), encoding='utf8')
print(base, '->', candidate)
