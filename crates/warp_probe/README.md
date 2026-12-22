# D3D11 sparse redraw comparison (Windows only)

This branch contains the measurement fixture on top of `f7071db0`. The
adapter override is local to this branch. The production change is a
separate commit. Use the same probe code on both builds.

## Setup

```powershell
git clone --single-branch --branch bench/warp-sparse-damage https://github.com/Stolasbaby/gpui.git gpui-measure
cd gpui-measure
git fetch origin perf/warp-sparse-damage
$candidate = '33677a6c3c745d1d443cb1bf5c79ef394b361779'
Remove-Item Env:PROBE_HARDWARE -ErrorAction SilentlyContinue
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_LTO = 'false'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
```

## Renderer probe

Build the two executables in a disposable worktree at the exact version
of the fixture used for the measurements. Run in a Visual Studio developer
shell with the Windows SDK, Rust 1.100.0 MSVC and Python 3.

```powershell
git worktree add --detach ../gpui-synthetic 2674a100
Push-Location ../gpui-synthetic
$tree = cargo tree --locked -p warp_probe -e normal,build,dev,features
if ($LASTEXITCODE -ne 0 -or $tree -match 'feature "test-support"') { throw 'Check the feature graph' }
cargo build --release --locked -p warp_probe
if ($LASTEXITCODE -ne 0) { throw 'Base build failed' }
Copy-Item target/release/warp_probe.exe target/before.exe
git cherry-pick --no-commit $candidate
if ($LASTEXITCODE -ne 0) { throw 'Cherry-pick failed' }
cargo build --release --locked -p warp_probe
if ($LASTEXITCODE -ne 0) { throw 'Candidate build failed' }
Copy-Item target/release/warp_probe.exe target/after.exe
```

Run the binaries sequentially. Each mode is bounded; below, a process that
doesn't exit within four minutes is stopped. Close other CPU-intensive programs.

```powershell
@'
import subprocess
for name in ('before', 'after'):
    for mode in ('smoke', 'quick', 'verify', 'window'):
        subprocess.run([f'target/{name}.exe', mode], timeout=240, check=True)
'@ | python -
if ($LASTEXITCODE -ne 0) { throw 'Probe failed' }
python ../gpui-measure/crates/warp_probe/compare.py target/before.exe target/after.exe target/measure.csv
Pop-Location
```

`compare.py` runs five before/after pairs followed by five after/before
pairs, with a 265-second deadline. `measure` submits 30 warmup and 240
measured frames for each synthetic 1920x1080 scene. It calls `render_changes`
with three rotating textures and flushes each frame. A one-pixel staging
copy and map drains the last frame at
each boundary. The primary number is `QueryProcessCycleTime` divided by the
frame count and 1e6, including WARP workers. `ms_per_frame` is wall time over
the batch divided by the frame count. Neither number includes scene building,
the final full-frame comparison, a compositor, or display vsync.

`verify` compares every BGRA byte against a fourth target drawn from scratch
for two 60-frame cycles per scene, including transitions between scenes.
`window` uses two real flip-sequential swap chains, with DirectComposition off
and on. It compares 120 back buffers per window against full renders before
`Present`, changing clear color and resizing the window. Use `PROBE_HARDWARE=1`
to check the hardware path. Unset it for WARP measurements.

`windows-warp.csv` contains the measured runs on Windows 11 x64, Intel
Core i5-10400F, Microsoft Basic Render Driver, Rust 1.100.0 MSVC. Compare
the median of all ten runs for each scene and revision. `base` is `f7071db0`,
`candidate` is `33677a6c`, and the probe code on both is `2674a100`.
The `checked` column counts full-frame comparisons outside timed batches;
the separate `verify` and `window` correctness runs aren't timing data.

## LoomDesktop (Windows x64, Swift 6.2.3)

Run from the original `gpui-measure` checkout after Setup. Put Loom next to
it. This uses the native window and Loom's own `--bench` scenarios. Only the
two `--shot` guards in `Window.swift` are disabled: the Rust `capture` feature would
enable `test-support`. Leave the Swift `LOOM_CAPTURE` define on so `--bench`
is available. The scenes and `Bench.swift` are unmodified.

```powershell
git clone https://github.com/TelegramMessenger/Loom.git ../Loom-warp
git -C ../Loom-warp checkout --detach 0f9d6934cb4f8069aa366c4fb988f11cc0f71d9c
@'
from pathlib import Path
loom = Path('../Loom-warp/Devkit')
manifest = loom / 'gpui/Cargo.toml'
text = manifest.read_text(encoding='utf-8')
pin = 'git = "https://github.com/TelegramMessenger/gpui", rev = "6504900fb8b78578317daa71dc972a682abdb8d2"'
assert text.count(pin) == 3
for crate in ['gpui', 'gpui_platform', 'gpui_renderer_metal']:
    text = text.replace(crate + ' = { ' + pin, crate + ' = { path = "../../../gpui-measure/crates/' + crate + '"')
manifest.write_text(text, encoding='utf-8')
window = loom / 'desktop/Sources/LoomDesktop/Window.swift'
text = window.read_text(encoding='utf-8')
assert text.count('#if LOOM_CAPTURE') == 2
window.write_text(text.replace('#if LOOM_CAPTURE', '#if false'), encoding='utf-8')
'@ | python -
$hostManifest = '../Loom-warp/Devkit/gpui/Cargo.toml'
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target'
$tree = cargo tree --manifest-path $hostManifest --features desktop -e normal,build,dev,features
if ($LASTEXITCODE -ne 0 -or $tree -match 'feature "test-support"') { throw 'Check the feature graph' }
function BuildHost($name) {
    cargo rustc --manifest-path $hostManifest --release --locked --lib --crate-type cdylib --features desktop
    if ($LASTEXITCODE -ne 0) { throw 'Host build failed' }
    New-Item -ItemType Directory -Path "target/desktop-$name"
    Copy-Item target/release/loom_gpui.dll "target/desktop-$name/loom_gpui.dll"
}
BuildHost base
Copy-Item target/release/loom_gpui.dll.lib target/desktop-base/loom_gpui.lib
git cherry-pick --no-commit $candidate
if ($LASTEXITCODE -ne 0) { throw 'Cherry-pick failed' }
BuildHost candidate
$env:LOOM_HOST_LIBRARY = (Resolve-Path target/desktop-base).Path
$env:LOOM_HOST_CAPTURE = '1'
$pkg = '../Loom-warp/Devkit/desktop'
swift build --package-path $pkg -c release --product LoomDesktop
if ($LASTEXITCODE -ne 0) { throw 'LoomDesktop build failed' }
$exe = Join-Path (swift build --package-path $pkg -c release --show-bin-path) 'LoomDesktop.exe'
python crates/warp_probe/desktop.py $exe target/smoke voice-playback --pairs 1 --frames 6
python crates/warp_probe/desktop.py $exe target/quick chat-fling-live --pairs 1 --frames 30
python crates/warp_probe/desktop.py $exe target/run1 voice-playback chat-selection chat-albums-loading player-morph-glass
python crates/warp_probe/desktop.py $exe target/run2 chat-fling-live media-grid-fling sticker-grid-fling everything-window
```

The driver runs the same executable with each DLL, alternating the order
between pairs. It requires a fresh output directory per batch and stops
after 270 seconds. Each run gets the original JSON from LoomDesktop.
`mcycles_per_frame` and `cpu_ms_per_frame` divide Loom's process counters
by the requested frames. They include the work in Loom's 20 settling
frames, not the 30 warmup frames. `layout_p95_ms` is the 95th percentile
of the Swift frame callbacks, not the renderer or display latency.

### Untimed comparison in LoomDesktop

On the candidate only, make a third DLL with `bench-support` to read the
window's actual back buffer. For each call to `draw`, it reads the partial
frame, redraws the same scene from scratch and checks every byte before
`Present`. Loom may skip identical frames, so the number of comparisons
need not be the same as the number of Swift frame callbacks.

```powershell
$features = 'desktop,gpui_platform/bench-support'
$tree = cargo tree --manifest-path $hostManifest --features $features -e normal,build,dev,features
if ($LASTEXITCODE -ne 0 -or $tree -match 'feature "test-support"') { throw 'Check the feature graph' }
cargo rustc --manifest-path $hostManifest --release --locked --lib --crate-type cdylib --features $features
if ($LASTEXITCODE -ne 0) { throw 'Verification build failed' }
New-Item -ItemType Directory -Path target/desktop-verify
Copy-Item target/release/loom_gpui.dll target/desktop-verify/loom_gpui.dll
$scenes = @(Get-ChildItem ../Loom-warp/Benchmarks/LoomLayoutBench/Scenes/*.swift |
    Select-String 'Scenario\("([\w-]+)"' -AllMatches |
    ForEach-Object { $_.Matches } | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
if ($scenes.Count -ne 34) { throw 'Check the scenario list' }
python crates/warp_probe/desktop.py $exe target/check1 $scenes[0..16] --verify --frames 60
python crates/warp_probe/desktop.py $exe target/check2 $scenes[17..33] --verify --frames 60
```
