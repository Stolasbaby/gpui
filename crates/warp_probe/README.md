# D3D11 opaque interiors (Windows only)

This branch contains the measurement fixture on top of `10c1208a`, including
the sparse damage mask from [#192](https://github.com/TelegramMessenger/gpui/pull/192).
The production change is [bb38f1fb](https://github.com/Stolasbaby/gpui/commit/bb38f1fbbb31c3492b1b1440bcfabb88f590c05e).
The fixture selects the adapter and holds the original opaque vertex shader
for independent pixel comparisons. Neither change ships with the optimization.

Run `python crates/warp_probe/results.py` from this checkout to reproduce
the tables from the included CSVs without building GPUI. Each percentage
compares the two medians. The pair count separately tells you how often
the candidate used less work or time than the baseline in the same pair.

## Setup

```powershell
git clone --single-branch --branch bench/warp-occlusion https://github.com/Stolasbaby/gpui.git gpui-measure
cd gpui-measure
git fetch origin perf/warp-occlusion
$candidate = 'bb38f1fbbb31c3492b1b1440bcfabb88f590c05e'
Remove-Item Env:PROBE_HARDWARE -ErrorAction SilentlyContinue
Remove-Item Env:PROBE_WARP_REPLAY -ErrorAction SilentlyContinue
Remove-Item Env:PROBE_OPAQUE_VS -ErrorAction SilentlyContinue
Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_LTO = 'false'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
function SaveBaselineShader {
    New-Item -ItemType Directory -Path target/occlusion -Force | Out-Null
    fxc.exe /nologo /T vs_4_1 /E opaque_quad_vertex /Fo target\occlusion\reference-vs.cso /O3 crates\gpui_renderer_d3d11\src\shaders.hlsl
    if ($LASTEXITCODE -ne 0) { throw 'Reference shader compilation failed' }
}
SaveBaselineShader
```

## Renderer probe

Build the two executables in a disposable worktree at the exact version
of the fixture used for the measurements. Run in a Visual Studio developer
shell with the Windows SDK, Rust 1.100.0 MSVC and Python 3.

```powershell
git worktree add --detach ../gpui-synthetic 6922f69a
Push-Location ../gpui-synthetic
SaveBaselineShader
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
import os, subprocess
for hardware in (False, True):
    env = dict(os.environ)
    if hardware:
        env['PROBE_HARDWARE'] = '1'
    for name in ('before', 'after'):
        for mode in (('gpu-smoke', 'gpu-quick') if hardware else ('smoke', 'quick')):
            subprocess.run([f'target/{name}.exe', mode], env=env, timeout=240, check=True)
    for mode in ('verify', 'window'):
        subprocess.run(['target/after.exe', mode], env=env, timeout=240, check=True)
'@ | python -
if ($LASTEXITCODE -ne 0) { throw 'Probe failed' }
python crates/warp_probe/compare.py target/before.exe target/after.exe target/windows-warp.csv
python crates/warp_probe/gpu.py target/before.exe target/after.exe target/windows-gpu.csv
Pop-Location
```

`compare.py` runs five before/after pairs followed by five after/before
pairs, with a 265-second deadline. `measure` submits 30 warmup and 120
measured frames for each synthetic 1920x1080 scene. It calls `render_changes`
with three rotating textures and flushes each frame. A one-pixel staging
copy and map drains the last frame at
each boundary. The primary number is `QueryProcessCycleTime` divided by the
frame count and 1e6, including WARP workers. `ms_per_frame` is wall time over
the batch divided by the frame count. Neither number includes scene building,
the final full-frame comparison, a compositor, or display vsync.

`gpu.py` runs ten alternating pairs on the hardware adapter, using full
redraws like a hardware window. Each process renders 240 warmup and 600
measured frames per scene. `take_gpu_stats` reports timestamp durations and
shader invocation counts from D3D11 queries. A disjoint timestamp fails the
run. The last frame of each measured batch is checked outside the timing.

`verify` compares every BGRA byte against a fourth target drawn from scratch
with the original opaque vertex shader. It covers two 60-frame cycles per
scene, including transitions between scenes. This explicitly exercises the
partial update path on both adapters, with the sparse mask only on WARP.
`window` uses two real flip-sequential swap chains, with DirectComposition off
and on. It compares 120 back buffers per window against full renders before
`Present`, changing clear color and resizing the window. Use `PROBE_HARDWARE=1`
to check the hardware path. Unset it for WARP measurements.

All 2,400 offscreen and 480 window comparisons matched. With Windows SDK
10.0.26100.0, `fxc /O3 /Qstrip_reflect` produced identical code for 15 of
the 16 shader entry points; only `opaque_quad_vertex` changed. The original
shader ignores the constant-buffer word used for the sparse mask flag.

[windows-warp.csv](windows-warp.csv) and [windows-gpu.csv](windows-gpu.csv)
were measured on Windows 11 x64, Intel Core i5-10400F, Microsoft Basic Render
Driver and NVIDIA GeForce RTX 5060, Rust 1.100.0 MSVC. Compare the median of
all ten runs for each scene and revision. Both use the fixture at `6922f69a`.

| Synthetic scene | WARP M cycles/frame (base → candidate) | RTX 5060 GPU µs/frame (base → candidate) | Pixel shader invocations on RTX 5060 |
|---|---:|---:|---:|
| `single` | 1.619 → 1.636 (+1.1%) | 41.90 → 33.28 (−20.6%) | −22.6% |
| `progress` | 14.592 → 14.147 (−3.0%) | 42.02 → 33.34 (−20.6%) | −22.5% |
| `scroll` | 84.185 → 47.339 (−43.8%) | 42.26 → 33.06 (−21.8%) | −22.7% |
| `full` | 187.214 → 111.710 (−40.3%) | 41.96 → 32.35 (−22.9%) | −22.6% |
| `cards` | 155.622 → 66.705 (−57.1%) | 55.54 → 31.31 (−43.6%) | −41.8% |
| `borders` | 156.680 → 56.082 (−64.2%) | 55.51 → 28.80 (−48.1%) | −46.4% |
| `overlay` | 252.930 → 66.465 (−73.7%) | 79.04 → 29.38 (−62.8%) | −59.7% |
| `circles` | 186.520 → 186.016 (−0.3%) | 73.46 → 73.52 (+0.1%) | 0% |
| `rectangles` | 45.303 → 46.305 (+2.2%) | 25.89 → 25.81 (−0.3%) | 0% |
| `translucent` | 155.389 → 155.306 (−0.1%) | 55.49 → 55.50 (+0.0%) | 0% |

The first four cases share a list of rounded message bubbles. The GPU
redraws all of them even when only a progress indicator changes. WARP uses
a small scissor for `single` and a sparse depth mask for `progress`. The
new opaque interiors are disabled when this mask is active. The five large
WARP savings repeated in all ten pairs. The remaining WARP cases had
overlapping ranges. The GPU vertex counts were identical throughout.

Median WARP wall time fell from 4.27 to 2.85 ms/frame for `scroll` and
from 11.49 to 3.85 ms/frame for `overlay`. The corresponding GPU p95s
fell from 44.10 to 34.66 µs and from 80.98 to 30.48 µs. These are draw
costs on different adapters. Neither measures interactive frame latency.

![Window check after resize, with DirectComposition](window.png)

## LoomDesktop (Windows x64, Swift 6.2.3)

Start in `gpui-measure` after Setup. Use another disposable worktree for
the exact fixture revisions. This uses the native window and Loom's own
`--bench` scenarios. Only the
two `--shot` guards in `Window.swift` are disabled: the Rust `capture` feature would
enable `test-support`. Leave the Swift `LOOM_CAPTURE` define on so `--bench`
is available. The scenes and `Bench.swift` are unmodified.

```powershell
git worktree add --detach ../gpui-desktop 6922f69a
Push-Location ../gpui-desktop
SaveBaselineShader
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
    text = text.replace(crate + ' = { ' + pin, crate + ' = { path = "../../../gpui-desktop/crates/' + crate + '"')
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
python crates/warp_probe/desktop.py $exe target/run3 chat-context-menu chat-emoji-wall chat-glass-chrome chat-history-prepend chat-rich-text chat-stream-burst
python crates/warp_probe/desktop.py $exe target/run4 chatlist-animated-rows chatlist-folders chatlist-hover-sweep chatlist-live chatlist-reorder emoji-picker-fling emoji-search-morph
python crates/warp_probe/desktop.py $exe target/run5 gift-grid-live media-grid-zoom media-viewer-morph modal-over-list nested-cards profile-parallax push-while-streaming
python crates/warp_probe/desktop.py $exe target/run6 search-results-fling search-typing sidebar-drag-reflow stories-collapse theme-switch window-resize
python crates/warp_probe/desktop.py $exe target/recheck1 emoji-picker-fling search-typing chatlist-folders --pairs 10
python crates/warp_probe/desktop.py $exe target/recheck2 chat-emoji-wall chat-glass-chrome push-while-streaming --pairs 10
python crates/warp_probe/desktop.py $exe target/recheck3 chat-fling-live sidebar-drag-reflow emoji-search-morph --pairs 10
```

The driver runs the same executable with each DLL, alternating the order
between pairs. It requires a fresh output directory per batch and stops
after 270 seconds. Each run gets the original JSON from LoomDesktop.
`mcycles_per_frame` and `cpu_ms_per_frame` divide Loom's process counters
by the requested frames. They include the work in Loom's 20 settling
frames, not the 30 warmup frames. `layout_p95_ms` is the 95th percentile
of the Swift frame callbacks, not the renderer or display latency.

### LoomDesktop results on WARP

[desktop.csv](desktop.csv) combines four alternating pairs of 120 requested
frames per scenario. Compare the candidate median to the baseline median in
each scenario, then take the geometric mean of those 34 ratios. The changes
were −0.124% for cycles, −0.286% for process CPU time, +1.203% for callback
p95, +0.099% for wall time and +0.107% for peak working set. The renderer
gains in the synthetic scenes do not translate into a general application
speedup in this suite.

[desktop-recheck.csv](desktop-recheck.csv) contains ten new pairs for nine
scenarios selected after that run. These are separate samples, excluded
from the suite average. Together the two CSVs cover 452 process launches
and 54,240 requested callbacks.

| Scenario | Cycles, first run | Cycles, recheck | Recheck pairs with fewer cycles | Callback p95, recheck | Wall time, recheck |
|---|---:|---:|---:|---:|---:|
| `emoji-picker-fling` | +4.8% | −4.0% | 8/10 | −7.4% | −0.1% |
| `search-typing` | +2.6% | +1.4% | 3/10 | −5.8% | +0.8% |
| `chatlist-folders` | +2.3% | +0.3% | 7/10 | +1.4% | +0.0% |
| `chat-emoji-wall` | −2.6% | −1.1% | 8/10 | −3.4% | +0.0% |
| `chat-glass-chrome` | −2.4% | −1.3% | 9/10 | −10.9% | +0.0% |
| `push-while-streaming` | −1.9% | −2.0% | 9/10 | −1.4% | −0.0% |
| `chat-fling-live` | +0.4% | −1.7% | 7/10 | −4.6% | +0.1% |
| `sidebar-drag-reflow` | +1.3% | +3.3% | 3/10 | +13.2% | +2.4% |
| `emoji-search-morph` | +2.0% | −1.2% | 4/10 | −12.1% | −0.0% |

The `chat-fling-live` p95 increase (+17.8%) did not repeat. The sidebar
increase did: 10.67 → 12.08 ms for the median callback p95 in the recheck,
with a range of 9.80–18.12 ms before and 9.86–19.57 ms after. The search
case also used more cycles in both sets. Process CPU time is particularly
noisy: `emoji-search-morph` was up 39.3% on that counter in the recheck
while its cycles fell by 1.2% and wall time barely moved.

### Untimed comparison in LoomDesktop

On the candidate only, make a third DLL with `bench-support` to read the
window's actual back buffer. For each call to `draw`, it reads the partial
frame, redraws the same scene with the baseline shader and checks every byte before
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

[verify.csv](verify.csv) combines both checks across all 34 scenarios.
`frames` counts requested callbacks; `matched` counts verified draws over
the lifetime of each process, including startup and settling. The 986 WARP
draws measured with the fixture at `6922f69a` matched byte for byte.

The hardware verification extension at `9c962edd` adds pipeline queries to
the verification DLL. For each real frame it saves the window back buffer,
then renders the same scene with the original and the new vertex shader.
Both redraws must match the saved pixels and issue the same number of
vertex shader invocations. These synchronous replays are for counts only.

```powershell
git cherry-pick --no-commit 9c962edd
if ($LASTEXITCODE -ne 0) { throw 'Hardware extension failed' }
cargo rustc --manifest-path $hostManifest --release --locked --lib --crate-type cdylib --features $features
if ($LASTEXITCODE -ne 0) { throw 'Hardware verification build failed' }
Copy-Item target/release/loom_gpui.dll target/desktop-verify/loom_gpui.dll
python crates/warp_probe/desktop.py $exe target/gpu-smoke voice-playback --verify --hardware --frames 6
python crates/warp_probe/desktop.py $exe target/gpu-quick chat-fling-live --verify --hardware --frames 30
python crates/warp_probe/desktop.py $exe target/gpu1 $scenes[0..16] --verify --hardware --frames 60
python crates/warp_probe/desktop.py $exe target/gpu2 $scenes[17..33] --verify --hardware --frames 60
```

[hardware.csv](hardware.csv) has one row per verified GPU draw. On the RTX
5060 all 986 matched. The pixel shader ran 1,355,361,393 times instead of
1,363,382,838 (−0.59% in total). Counts fell in 29 scenarios and were equal
in five. The largest drop was `push-while-streaming` (−2.3%). These scenes
have much less area covered by eligible fills than the synthetic cards.

### Isolating the shader in one DLL

The `--same-host` control uses the same `desktop-candidate/loom_gpui.dll`
on both sides. The fixture selects the vertex bytecode once at pipeline
creation and the driver checks the selection in each process's log. All
other code, including sparse-damage flag handling, is common to both sides.

```powershell
git cherry-pick --no-commit a7d15b64
if ($LASTEXITCODE -ne 0) { throw 'Shader switch failed' }
cargo rustc --manifest-path $hostManifest --release --locked --lib --crate-type cdylib --features desktop
if ($LASTEXITCODE -ne 0) { throw 'Switch build failed' }
Copy-Item target/release/loom_gpui.dll target/desktop-candidate/loom_gpui.dll
python crates/warp_probe/desktop.py $exe target/switchsmoke sidebar-drag-reflow --same-host --pairs 1 --frames 6
python crates/warp_probe/desktop.py $exe target/switchquick search-typing --same-host --pairs 1 --frames 30
python crates/warp_probe/desktop.py $exe target/switchrun sidebar-drag-reflow search-typing --same-host --pairs 20
```

[desktop-switch.csv](desktop-switch.csv) adds 80 launches and 9,600
requested callbacks. The sidebar change did not repeat at its earlier
size: 84.492 → 84.075 M cycles/frame (−0.5%, 11/20 pairs lower), callback
p95 +0.5%, wall time +0.4%. Search still used more cycles: 21.551 → 21.853
M (+1.4%, 7/20 lower), callback p95 +8.3%, wall time +0.5%. The search
cycle ranges were 20.609–22.964 and 20.748–28.079 M. The median paired
change was −0.24% with the baseline first and +1.35% in the other order.

### Replaying the same WARP update

To separate rendering from the work of running the app, replay each
nonempty damage region on the same back buffer. Both shaders see the same
quads, atlas, scissor and sparse mask. The verification DLL warms each
shader once per update, then runs four alternating pairs of four draws per
shader. Each batch includes a one-pixel synchronization. Full BGRA checks
after each batch and the comparison against a full redraw are outside the
timing. This keeps the scene fixed and the caches hot. It measures
`render_region`, excluding damage calculation, layout and presentation.

```powershell
git cherry-pick --no-commit bfd6df0e
if ($LASTEXITCODE -ne 0) { throw 'Replay extension failed' }
$tree = cargo tree --manifest-path $hostManifest --locked --features $features -e normal,build,dev,features
if ($LASTEXITCODE -ne 0 -or $tree -match 'feature "test-support"') { throw 'Check the feature graph' }
cargo rustc --manifest-path $hostManifest --release --locked --lib --crate-type cdylib --features $features
if ($LASTEXITCODE -ne 0) { throw 'Replay build failed' }
Copy-Item target/release/loom_gpui.dll target/desktop-verify/loom_gpui.dll
$env:PROBE_WARP_REPLAY = '1'
python crates/warp_probe/desktop.py $exe target/replaysmoke search-typing --verify --frames 6
python crates/warp_probe/desktop.py $exe target/replayquick sidebar-drag-reflow --verify --frames 30
python crates/warp_probe/desktop.py $exe target/replayrun sidebar-drag-reflow search-typing push-while-streaming --verify --frames 120
Remove-Item Env:PROBE_WARP_REPLAY
python crates/warp_probe/replays.py target/replayrun
Pop-Location
```

[replay.csv](replay.csv) contains 5,984 timed redraws of 187 distinct
updates. For each update, take the median of each shader's four batches
divided by four draws. The numbers below average those per-update medians.
All 187 original back buffers matched a full redraw. Each replay batch
also matched the buffer it redrew.

| Scenario | Updates | WARP M cycles/draw | Updates with fewer cycles | Wall ms/draw |
|---|---:|---:|---:|---:|
| `sidebar-drag-reflow` | 101 | 77.044 → 76.706 (−0.44%) | 70 | 3.517 → 3.549 (+0.90%) |
| `search-typing` | 32 | 22.812 → 22.858 (+0.20%) | 12 | 1.542 → 1.569 (+1.76%) |
| `push-while-streaming` | 54 | 69.651 → 67.897 (−2.52%) | 53 | 3.306 → 3.213 (−2.82%) |

Search is a tradeoff. It also showed no reduction in hardware pixel shader
invocations. The extra vertex work has little to offset it there. The
replays do not explain the full variation in process-wide timing.
