# D3D11 glyph atlas: page size, memory and upload cost

Windows measurements for [Loom #630](https://github.com/TelegramMessenger/Loom/issues/630).
Compared GPUI `1b927f608af542ec8b6ea0fb774a44fa11328182` with
[`e2f81aca`](https://github.com/Stolasbaby/gpui/commit/e2f81aca9ecfe00d83bc4cc2380301bb539d22aa).
The probe selects the D3D11 adapter explicitly on both sides. Only this branch
contains the probe and the benchmark. The candidate changes neither adapter
selection nor the shaders.

To check the included results without building anything, run these commands
from the root of this branch with Python 3.10+:

```powershell
python atlas-probe/results.py atlas-probe/captures.csv --streams atlas-probe
python atlas-probe/results.py atlas-probe/repeat/captures.csv --streams atlas-probe/repeat
python atlas-probe/results.py atlas-probe/desktop.csv
python atlas-probe/results.py atlas-probe/desktop-repeat.csv
python atlas-probe/results.py atlas-probe/stress-warp.csv
python atlas-probe/results.py atlas-probe/stress-gpu.csv
```

## What the 34 LoomDesktop scenes allocate

The baseline reserves a whole 1024×1024 texture on the first glyph of each
kind. On both adapters the largest total packed area reported by `etagere` in
the 60-frame pass was 393,344 bytes including shelf slack. The largest
allocated bottom was row 136 for subpixel text and 56 for color glyphs.
These runs had no monochrome, bitmap image or dedicated pages.

| Scenes | Peak live atlas texel bytes, MiB | Change |
|---|---:|---:|
| 29 with subpixel and color glyphs | 8 → 1 | −87.5% |
| 4 with only a small subpixel page | 4 → 0.5 | −87.5% |
| `profile-parallax` | 4 → 4 | 0% |

`profile-parallax` crosses the 128-row boundary on draw 13. The old page and
its replacement can both be in flight. The candidate keeps the same logical
allocator for the lifetime of a page, so the allocation coordinates, number
of pages and texture IDs are independent of that transition.

[Captures](captures.csv) are a separate pass with 60 requested frames per
scene. `pages.rs` follows each live shader resource view to its texture and
calls `GetDesc`. It checks width × height × bytes per pixel against
`texture_bytes()`, checks the allocator size and counts live keys. `peak_bytes`
is the maximum sum of these texture sizes in a draw. It excludes alignment,
old resources still in flight and driver allocations.

`local_peak` and `nonlocal_peak` are the highest per-process DXGI
`QueryVideoMemoryInfo().CurrentUsage` samples for each segment on the RTX 5060.
They include other allocations. Sampling happens immediately before each
diagnostic readback. The readbacks themselves can affect later samples.
Local usage fell in 33 scenes (median difference −7 MiB, geometric mean
change −23.81%). The exception, `profile-parallax`, went from 18.29 to
18.81 MiB. Non-local usage had a median difference of zero (+0.02% geometric
mean). These are sampled values, not a driver high-water counter.

### What was compared

`capture.rs` reads the BGRA buffer before `Present` and records the dimensions,
all of `Scene::batches()` and every `AtlasTile` on monochrome, subpixel and
polychrome sprites. `desktop.py` records logical page state separately: kind,
index, image and dedicated flags, width, occupied bytes, highest allocated
row and key count. Only physical height and texture bytes may differ there.

| Adapter | Draws before | Draws after | Ordered runs matched |
|---|---:|---:|---:|
| [Microsoft Basic Render Driver (WARP)](frames-warp.csv) | 990 | 988 | 890/890 |
| [NVIDIA GeForce RTX 5060](frames-gpu.csv) | 988 | 986 | 890/890 |

A strict comparison by draw index first failed on WARP at draw 7 of
`chat-context-menu`. The window can present the same frame an extra time.
Two baseline captures alone had 986 and 990 draws, including two vs three
copies of the same menu frame. `frames.py` compares independent recordings.
It groups only consecutive draws that match **byte for byte** in BGRA,
layout and logical pages together. Both ordered sequences must then match
in full, including the last draw. The CSVs retain both repeat counts and
SHA-256 digests of the compared bytes. Six runs differed in repeat count on
WARP and two on the RTX 5060. No tolerance, frame search or dropped prefix.

In a [second hardware pass](repeat/captures.csv) I ran the candidate first
and doubled the requested frames to 120 for six scenes. The local peaks fell
by 7 MiB for `chat-rich-text`, `emoji-picker-fling` and `everything-window`,
6.96 MiB for `nested-cards` and 3.5 MiB for `media-viewer-morph`. The extra
0.50 MiB on `profile-parallax` repeated. All [274 ordered runs](repeat/frames-gpu.csv)
matched (281 baseline and 280 candidate draws).

## Native process measurements

[All 34 scenes on WARP](desktop.csv): 272 fresh processes, four pairs per
scene, 120 requested frames apiece. Both launch orders occur twice per
scene. `commit.py` assigns the child to a new Windows job immediately
after launch and reads `JobObjectExtendedLimitInformation.PeakProcessMemoryUsed`
after exit. That counter measures commit while in the job. Loom's own
`peakMegabytes` uses the process lifetime `PeakWorkingSetSize`. Untouched
committed pages need not be resident.

| Metric | Geometric mean change | Lower in pairs |
|---|---:|---:|
| Peak process commit | −13.705% | 135/136 |
| Peak working set | +0.023% | 67/136 |
| Process cycles / frame | −0.092% | 65/136 |
| Process CPU time / frame | +3.171% | 55/136 |
| Swift frame callback p95 | −0.579% | 73/136 |
| Elapsed time | −0.457% | 70/136 |

For each scene, divide the candidate median by the baseline median, then
take the geometric mean of those ratios, weighting scenes equally. The
median difference across scenes was −6.93 MiB of commit and +0.016 MiB
of working set. In 33 scenes every candidate commit reading was below
every corresponding baseline reading. Only `profile-parallax` overlapped.
Working set median changes ranged from −0.59% to +0.51%. No measured
improvement on the Windows Arena memory metric.

`Bench.swift` starts process counters after 30 warmup frames; the counters
include the last 20 settling frames. `mcycles` and `cpu_ms` divide by
the requested frame count. `wall_ms` covers the entire interval. `p95_ms`
is the nearest-rank p95 of the requested Swift frame callbacks, not GPU
time or display latency. Process CPU time varied substantially. Even its
largest median changes (−39% for `player-morph-glass` and +39% for
`chatlist-live`) had overlapping sample ranges. The cycle and p95 ranges
also overlapped in every scene. That alone does not establish equivalence.

[Recheck](desktop-repeat.csv): eight new pairs for each of 12 scenes, chosen
to include the timing outliers, both large and small windows, and the growth
case. Commit fell in 91/96 pairs, including 88/88 outside `profile-parallax`.
The geometric mean changes were −13.36% commit, +0.05% working set, +0.14%
cycles, −4.50% CPU time, −0.70% callback p95 and +0.14% elapsed time. The
largest initial cycle increase (`nested-cards`, +11.26% with +21.22% p95)
was +0.40% with −3.05% p95 this time. `chat-fling-live` still had a higher
CPU time median (+14.42%, lower in 4/8 pairs); its cycles changed by −0.27%.
`chat-rich-text` cycles were +1.97%, p95 +4.38% and elapsed time +1.10%.
I would not infer a general application speed change from these timings.

## Upload stress test

[WARP](stress-warp.csv) and [RTX 5060](stress-gpu.csv) each have eight pairs
of processes, alternating which build runs first. Each process runs nine
workloads in two modes, three warmups and 20 measured rounds per mode.
The table shows median upload time in microseconds across the eight process
medians. It includes key lookup, allocation, any copy command and uploads
on the calling thread. The GPU column is still host time.

| Cold page workload | WARP, µs | RTX 5060, µs |
|---|---:|---:|
| 384 small subpixel glyphs | 315.1 → 204.8 | 593.3 → 576.8 |
| 64 color glyphs, 32×32 | 212.3 → 100.8 | 207.9 → 181.7 |
| 100 masks, 64×64 | 263.1 → 389.6 | 243.9 → 269.1 |
| 9 masks, 256×256 (starts full) | 312.0 → 322.2 | 143.0 → 143.0 |
| 16×16 then three 512-wide tiles | 439.0 → 566.7 | 150.6 → 281.9 |
| 384 mixed color tiles | 673.9 → 813.3 | 910.8 → 850.1 |
| 4,096 subpixel glyphs, one full page | 2,525.6 → 2,736.0 | 7,578.8 → 7,510.1 |
| 3,072 color glyphs, three full pages | 3,564.2 → 3,710.0 | 6,300.6 → 6,421.2 |
| 4 dedicated textures | 94.9 → 98.1 | 367.7 → 360.4 |

Small text and emoji uploads improved in all eight WARP pairs. Dense cold
loads can cost more: a second texture and view plus one copy. The four-tile
boundary case took 131 µs longer on the RTX 5060 (+87%, slower in all eight
pairs). Reusing that page changed upload time by +0.2%. The 100-mask cold
case cost 127 µs more on WARP (+48%); its refill changed by +0.6%. A page
that outgrows the short texture stays full until the last key is removed.

`cold` removes all keys. `refill` retains the first key; for multi-page
loads the other pages are still recreated. An empty render and readback
separate rounds. `cycles` is `QueryThreadCycleTime` over the insert loop;
`upload_ns` measures that loop with `Instant`. `drained_ns` extends the
interval through a subsequent empty render and synchronous readback. It
includes that overhead and is not a GPU timer. Outside the timer, the probe
looks up all tiles again, asserts the expected misses, renders them and
checks every 4×4 output block against its expected BGRA. It checks for zero
remaining page bytes after each workload. Both builds must report the same
logical page and cache miss counts in every round.

## Reproduce on Windows

Tested on Windows 11 x64 build 26300, Core i5-10400F (6 cores, 12 threads),
Microsoft Basic Render Driver and GeForce RTX 5060 (32.0.16.1714). Use a
Visual Studio developer PowerShell with the Windows SDK (10.0.26100.0),
Rust 1.100.0 MSVC, Swift 6.2.3 and Python 3.10 or newer. Leave Python
assertions enabled. Start with fresh sibling directories. This uses the
original benchmark and Swift scenes from the pinned Loom revision. Only the
two `--shot` guards in `Window.swift` are disabled: linking the Rust `capture`
feature would turn on `test-support`. Swift still needs `LOOM_CAPTURE` for
`--bench`.

```powershell
git clone --branch bench/d3d11-atlas-pages https://github.com/Stolasbaby/gpui.git gpui-measure
git clone https://github.com/TelegramMessenger/Loom.git Loom-warp
git -C Loom-warp checkout --detach 0f9d6934cb4f8069aa366c4fb988f11cc0f71d9c
Set-Location gpui-measure
git checkout --detach e6b43a8b4cae0944758c371b8469a1971c127b1b
@'
from pathlib import Path
devkit = Path('../Loom-warp/Devkit')
manifest = devkit / 'gpui/Cargo.toml'
text = manifest.read_text(encoding='utf8')
pin = 'git = "https://github.com/TelegramMessenger/gpui", rev = "6504900fb8b78578317daa71dc972a682abdb8d2"'
assert text.count(pin) == 3
for crate in ['gpui', 'gpui_platform', 'gpui_renderer_metal']:
    text = text.replace(crate + ' = { ' + pin, crate + ' = { path = "../../../gpui-measure/crates/' + crate + '"')
manifest.write_text(text, encoding='utf8')
window = devkit / 'desktop/Sources/LoomDesktop/Window.swift'
text = window.read_text(encoding='utf8')
assert text.count('#if LOOM_CAPTURE') == 2
window.write_text(text.replace('#if LOOM_CAPTURE', '#if false'), encoding='utf8')
'@ | python -
cargo tree --manifest-path ../Loom-warp/Devkit/gpui/Cargo.toml --features desktop > $null
if ($LASTEXITCODE) { throw 'Check local dependencies' }
python atlas-probe/build.py before
if ($LASTEXITCODE) { throw 'Host build failed' }
Copy-Item target/release/loom_gpui.dll.lib target/atlas/before/loom_gpui.lib
$env:LOOM_HOST_LIBRARY = (Resolve-Path target/atlas/before).Path
$env:LOOM_HOST_CAPTURE = '1'
swift build --package-path ../Loom-warp/Devkit/desktop -c release --product LoomDesktop
if ($LASTEXITCODE) { throw 'LoomDesktop build failed' }
python atlas-probe/build.py snapshot-before --capture
python atlas-probe/build.py stress-before --stress
git cherry-pick --no-commit e2f81aca9ecfe00d83bc4cc2380301bb539d22aa
if ($LASTEXITCODE) { throw 'Candidate did not apply' }
python atlas-probe/build.py after
python atlas-probe/build.py snapshot-after --capture
python atlas-probe/build.py stress-after --stress
```

`build.py` checks the feature graph and uses Cargo Release with debug info
and LTO off, 16 codegen units. The timed hosts use `desktop`; only the
diagnostic hosts add `gpui_platform/bench-support`. The standalone stress
executable uses `bench-support`. Keep `loom_gpui.dll` out of the directory
containing `LoomDesktop.exe`; the launcher prepends one host directory to
`PATH` for each child. The same Swift executable loads both hosts. Run one
batch at a time. Outputs in `target/atlas` must be fresh and each batch has
a 270-second limit. The four full recordings take several GiB each.

```powershell
python atlas-probe/desktop.py warp-baseline --capture snapshot-before --references verify-warp --frames 60
python atlas-probe/desktop.py warp-candidate --capture snapshot-after --references candidate-warp --frames 60
python atlas-probe/desktop.py gpu-baseline --capture snapshot-before --references verify-gpu --frames 60 --hardware
python atlas-probe/desktop.py gpu-candidate --capture snapshot-after --references candidate-gpu --frames 60 --hardware
$d = 'target/atlas'
python atlas-probe/frames.py $d/verify-warp $d/candidate-warp --save $d/frames-warp.csv
python atlas-probe/frames.py $d/verify-gpu $d/candidate-gpu --save $d/frames-gpu.csv
python atlas-probe/results.py $d/warp-baseline/results.csv $d/warp-candidate/results.csv $d/gpu-baseline/results.csv $d/gpu-candidate/results.csv --streams $d
$subset = 'chat-rich-text','emoji-picker-fling','everything-window','media-viewer-morph','nested-cards','profile-parallax'
python atlas-probe/desktop.py recheck-gpu-after $subset --hardware --frames 120 --capture snapshot-after --references check-after
python atlas-probe/desktop.py recheck-gpu-before $subset --hardware --frames 120 --capture snapshot-before --references check-before
New-Item -ItemType Directory $d/repeat
python atlas-probe/frames.py $d/check-before $d/check-after --save $d/repeat/frames-gpu.csv
python atlas-probe/results.py $d/recheck-gpu-before/results.csv $d/recheck-gpu-after/results.csv --streams $d/repeat
python atlas-probe/stress.py stress-warp --pairs 8 --rounds 20
python atlas-probe/stress.py stress-gpu --pairs 8 --rounds 20 --hardware
```

For a strict one-for-one replay, pass the **baseline** `--references`
directory and `--compare` to the candidate under a new batch name. This
mode will also reject extra identical presentations. A mismatch aborts the
batch, even when the process itself returns success.

### Timed desktop batches

```powershell
$scenes = @(Get-ChildItem ../Loom-warp/Benchmarks/LoomLayoutBench/Scenes/*.swift |
    Select-String 'Scenario\("([\w-]+)"' -AllMatches |
    ForEach-Object { $_.Matches } | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
if ($scenes.Count -ne 34) { throw 'Check the Loom revision' }
python atlas-probe/desktop.py timings-a $scenes[0..8] --frames 120 --pairs 4
python atlas-probe/desktop.py timings-b $scenes[9..17] --frames 120 --pairs 4
python atlas-probe/desktop.py timings-c $scenes[18..26] --frames 120 --pairs 4
python atlas-probe/desktop.py timings-d $scenes[27..33] --frames 120 --pairs 4
python atlas-probe/results.py $d/timings-a/results.csv $d/timings-b/results.csv $d/timings-c/results.csv $d/timings-d/results.csv
python atlas-probe/desktop.py repeat-a nested-cards chatlist-reorder chat-rich-text chatlist-live emoji-picker-fling profile-parallax --frames 120 --pairs 8
python atlas-probe/desktop.py repeat-b chat-albums-loading chat-selection chat-fling-live everything-window search-typing player-morph-glass --frames 120 --pairs 8
python atlas-probe/results.py $d/repeat-a/results.csv $d/repeat-b/results.csv
```

### Local build IDs

SHA-256 of the files used for this run. Local build paths and tools can
affect the binaries.

```text
161d8b89f187b7d173ca734759d0df055f5157a3c2eb7eed37c883457904ff5c  LoomDesktop.exe
2bd49b8608fd93cbfb3112cb98126356a6b46984d3cc837e086f7f8961404701  Devkit/gpui/Cargo.lock
cb0aa301ca42985e79e0f1c6726506f2cef86db4553725ab9a448088866a5315  GPUI Cargo.lock
8fe497ba5d70aba308873bb1cad4212c324975ed1b86f32c4a90e376de7ffe3d  before/loom_gpui.dll
d2c65c0328c710e308f4b231e623a2d4b2651e2e3fa0f335720b8f3deddc67f5  after/loom_gpui.dll
d4ac482cd94d06310a87f148cbb55b4850898d9c748f6967825e0ba70258da09  snapshot-before/loom_gpui.dll
7b374f895b2696ba5a563c9f0fbeaf69a7a07600bc02fdf4f4a7d339eb7ed897  snapshot-after/loom_gpui.dll
4da4b240e4747fe42219c9d26bdd61474a409b0c919c3cf213245fad8b13d3e4  stress-before/atlas_pages.exe
0c4a837670e0596ff7f6e06337bf1359f1ef1b94a671a082901b53facbeec229  stress-after/atlas_pages.exe
```

### Failure path

The [test-only diff](fail-view.diff) injects an error between texture and view
creation on a growing page and again while reusing a released index. Run in
a separate clean checkout of `e2f81aca` with `gpui-measure` next to it:

```powershell
git apply ../gpui-measure/atlas-probe/fail-view.diff
cargo test --locked -p gpui_renderer_d3d11 --all-features --lib incomplete_upload_does_not_grow -- --test-threads=1
```

The old view, live allocation count, byte count and damage state survived;
retrying used the expected shelf and the released index. Removing the
rollback made the count assertion fail (3 vs 2). Removing the copy made the
unmodified `growing_the_glyph_atlas_preserves_recorded_sprites` test fail
when comparing partial and full redraws. Neither fault is in the PR.
