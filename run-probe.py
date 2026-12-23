"""From the PR checkout on Windows: python <folder>/run-probe.py (Python 3.11+)."""
from pathlib import Path
import os
import re
import subprocess as sp
import tempfile
import tomllib

root = Path.cwd()
here = Path(__file__).resolve().parent
direct_write = 'crates/gpui_platform_windows/src/direct_write.rs'
linear = 'fe75d541dd14c2ae328f76a1bd47f38bb13d7f6a'
lock = tomllib.loads((root/'Cargo.lock').read_text(encoding='utf8'))
package, = [p for p in lock['package'] if p['name']=='unicode-segmentation']
registry = Path(os.environ.get('CARGO_HOME',Path.home()/'.cargo'))/'registry/src'
dep, = registry.glob('index.crates.io-*/unicode-segmentation-'+package['version'])
edition = tomllib.loads((dep/'Cargo.toml').read_text(encoding='utf8'))['package']['edition']

def extract(text, pattern):
    block, = re.findall(pattern, text, re.M | re.S)
    return block+'\n'

def read(name):
    return (root/name).read_text(encoding='utf8')

font = extract(read('crates/gpui/src/text_system.rs'),r'^#\[derive\([^\n]+\)\]\n#\[repr\(C\)\]\npub struct FontId\(pub usize\);')
run = extract(read('crates/gpui/src/text_system/line_layout.rs'),r'^pub struct FontRun \{.*?^\}')
pattern = r'^fn grapheme_aligned_runs<.*?^\}'
first = extract(sp.check_output(['git','show',linear+':'+direct_write]).decode('utf8'),pattern)
second = extract(read(direct_write),pattern)
assert first != second and 'GraphemeCursor' in second

with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    out = work/'out'
    out.mkdir()
    (work/'probe.rs').write_bytes((here/'probe.rs').read_bytes())
    (out/'actual.rs').write_text(font+'#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n'+run+first,encoding='utf8')
    (out/'variant.rs').write_text('use unicode_segmentation::GraphemeCursor;\n'+second.replace('grapheme_aligned_runs','candidate'),encoding='utf8')
    (out/'unicode.rs').write_text(f'#[allow(dead_code)]\n#[path = "{dep.as_posix()}/tests/testdata/mod.rs"]\nmod data;\n',encoding='utf8')
    rustc = ['rustc','-O','-Ccodegen-units=1','--out-dir',out]
    sp.run([*rustc,'--edition='+edition,'--crate-type=rlib','--crate-name=unicode_segmentation',dep/'src/lib.rs'],check=True)
    sp.run([*rustc,'--edition=2024','--extern',f'unicode_segmentation={out / "libunicode_segmentation.rlib"}',
            '--cfg','compare',work/'probe.rs','--crate-name=pair'],check=True)
    for action in ['check','measure']:
        sp.run([out/'pair.exe',action],check=True)
