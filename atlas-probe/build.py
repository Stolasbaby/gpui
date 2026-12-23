"""Build one isolated Windows LoomDesktop host in target/atlas."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("name")
mode = parser.add_mutually_exclusive_group()
mode.add_argument("--capture", action="store_true")
mode.add_argument("--stress", action="store_true")
args = parser.parse_args()
out = Path("target/atlas/rebase", args.name)
if out.exists():
    parser.error(f"Host {out} already exists")
env = dict(os.environ, CARGO_TARGET_DIR=str(Path("target").resolve()),
           CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_LTO="false",
           CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16")
if args.stress:
    flags = ["--locked", "-p", "gpui_platform", "--features", "bench-support"]
else:
    features = "desktop,gpui_platform/bench-support" if args.capture else "desktop"
    flags = ["--manifest-path", "../Loom-warp/Devkit/gpui/Cargo.toml", "--locked", "--features", features]
tree = subprocess.check_output(["cargo", "tree", *flags, "-e", "normal,build,dev,features"], env=env)
if b'feature "test-support"' in tree:
    raise ValueError("Check feature isolation")
if args.stress:
    import json
    result = subprocess.check_output(["cargo", "build", *flags, "--release", "--bench", "atlas_pages",
                                      "--message-format=json-render-diagnostics", "-j3"], env=env)
    source, = [Path(m["executable"]) for m in map(json.loads, result.splitlines())
               if m.get("executable") and m["target"]["name"] == "atlas_pages"]
    name = "atlas_pages.exe"
else:
    subprocess.run(["cargo", "rustc", *flags, "--release", "--lib", "--crate-type", "cdylib", "-j3", "--quiet"],
                   env=env, check=True)
    source, name = Path("target/release/loom_gpui.dll"), "loom_gpui.dll"
out.mkdir(parents=True)
artifact = out / name
shutil.copyfile(source, artifact)
print(artifact, hashlib.sha256(artifact.read_bytes()).hexdigest())
