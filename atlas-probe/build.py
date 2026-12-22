"""Build one isolated Windows LoomDesktop host in target/atlas."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("name")
parser.add_argument("--capture", action="store_true")
args = parser.parse_args()
out = Path("target/atlas", args.name)
if out.exists():
    parser.error(f"Host {out} already exists")
env = dict(os.environ, CARGO_TARGET_DIR=str(Path("target").resolve()),
           CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_LTO="false",
           CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16")
features = "desktop,gpui_platform/bench-support" if args.capture else "desktop"
flags = ["--manifest-path", "../Loom-warp/Devkit/gpui/Cargo.toml", "--locked", "--features", features]
tree = subprocess.check_output(["cargo", "tree", *flags, "-e", "normal,build,dev,features"], env=env)
if b'feature "test-support"' in tree:
    raise ValueError("Check feature isolation")
subprocess.run(["cargo", "rustc", *flags, "--release", "--lib", "--crate-type", "cdylib", "-j6", "--quiet"],
               env=env, check=True)
out.mkdir(parents=True)
dll = out / "loom_gpui.dll"
shutil.copyfile("target/release/loom_gpui.dll", dll)
print(dll, hashlib.sha256(dll.read_bytes()).hexdigest())
