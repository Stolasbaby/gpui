# D3D11: backing the first 512×512 glyph page

Windows measurements for [GPUI #471](https://github.com/TelegramMessenger/gpui/pull/471).
Baseline: [`a69089a71`](https://github.com/TelegramMessenger/gpui/commit/a69089a7169119c541097d4c38e9852a97ee40b9),
including #389, #431, #637 and #680. Candidate: [`ee9529894`](https://github.com/Stolasbaby/gpui/commit/ee95298948d601f2156776686f289d41326fcc91).
The logical page sizes, tile positions and batch boundaries are the same in
both builds. Only a first packed non-image page whose first tile is at most
128 pixels tall starts with less physical storage. At the first crossing it
copies the old 512×128 mip into a 512×512 texture before uploading the tile.
The old and new resources can coexist until outstanding GPU work completes.

To check the data from this directory's parent with Python 3.10+:

```powershell
python atlas-probe/results.py atlas-probe/captures.csv --streams atlas-probe --independent-gpu atlas-probe/first-gpu-streams.csv
python atlas-probe/results.py atlas-probe/reverse/captures.csv --streams atlas-probe/reverse
python atlas-probe/results.py atlas-probe/repeat/captures.csv --streams atlas-probe/repeat
python atlas-probe/results.py atlas-probe/desktop.csv
python atlas-probe/results.py atlas-probe/desktop-repeat.csv
python atlas-probe/results.py atlas-probe/stress-warp.csv
python atlas-probe/results.py atlas-probe/stress-gpu.csv
```

## Texture and video memory

[Diagnostic pass](captures.csv): 60 requested frames per scene. `pages.rs`
reads the shader view's D3D11 texture descriptor, checks its dimensions and
format against `texture_bytes` and counts allocations. `peak_bytes` is the
largest sum of live atlas texel bytes seen at a draw. It excludes alignment,
in-flight resources, staging buffers and driver overhead. `occupied_bytes`
counts allocated rectangles, including the allocator's shelf slack.

Both baseline recordings have one 1 MiB subpixel texture per scene, plus a
1 MiB color glyph texture in 29 scenes. The last occupied shelf of color
glyphs reached at most row 88. On the subpixel page, seven scenes had a
shelf past row 128: `chat-rich-text`, `chat-stream-burst`, `everything-window`,
`modal-over-list`, `profile-parallax`, `push-while-streaming` and
`sidebar-drag-reflow` (maximum: 200). Shelf slack is not itself an upload;
growth depends on the actual bottom of an inserted tile.

On both adapters 33 of 34 scenes had a smaller live atlas. The median
difference was −1.5 MiB and the geometric mean of the peak ratios was 0.3061
(−69.39%). The same grouping held in the [reverse-order RTX run](reverse/captures.csv).

| Scenes | Peak live atlas before → after | Change |
|---:|---:|---:|
| 23 | 2 → 0.5 MiB | −75% |
| 6 | 2 → 1.25 MiB | −37.5% |
| 4 | 1 → 0.25 MiB | −75% |
| 1 (`profile-parallax`) | 1 → 1 MiB | 0% |

The RTX columns `local_peak` and `nonlocal_peak` are maxima of per-process
`IDXGIAdapter3::QueryVideoMemoryInfo().CurrentUsage` samples for each segment,
taken just before each readback. These include allocations outside the atlas.
Readbacks themselves can affect later samples. They are not driver high-water
counters. In the [second hardware pass](repeat/captures.csv) the candidate
ran first, with 120 frames per scene.

Across 34 scenes, local usage fell by 6.18% in the first pass and 6.20% in
reverse order (geometric means). Both passes had 33 decreases and one
increase. `profile-parallax` grew from 14.46 to 14.69 MiB in the first
pass and from 14.46 to 14.71 MiB in reverse order. It grew the short page
and kept the same final atlas size. Nonlocal usage had a zero median change
in both passes. The six-scene repeat had five decreases and one increase
in local usage (−3.58% geometric mean). These are DXGI samples, not RSS.

## What matched

`capture.rs` reads the entire BGRA buffer before `Present`, plus the dimensions,
all of `Scene::batches()` and every monochrome, subpixel and polychrome sprite's
`AtlasTile`. `desktop.py` records each logical page's kind, index, image and
dedicated flags, allocator dimensions, occupied bytes, highest allocated row
and live key count. Physical height and texel bytes are allowed to differ.

Independent window runs sometimes present the same frame more than once.
`frames.py` groups **only consecutive byte-identical** BGRA, layout and
logical state together. It compares both ordered streams in full, without a
tolerance or a search for a later matching frame. Each CSV preserves the
two repeat counts and SHA-256 digests of the compared bytes.

| Adapter | Draws before | Draws after | Ordered runs matched | Runs with different repeat counts |
|---|---:|---:|---:|---:|
| [WARP](frames-warp.csv) | 1009 | 1008 | 892 | 1 |
| [RTX 5060, reverse order](reverse/frames-gpu.csv) | 986 | 986 | 890 | 0 |
| [RTX 5060, six scenes](repeat/frames-gpu.csv) | 278 | 278 | 274 | 0 |

The [first RTX pass](first-gpu-streams.csv) had 1,001 draws before and
1,003 after. 33 of the 34 scene streams matched. `emoji-picker-fling`
had 26 runs before and 27 after. The candidate had an additional distinct
second frame, with a different draw list as well as different pixels. The
other 26 runs matched in order. The CSV keeps both sequences in full. The
extra frame's BGRA, layout and logical-state hashes match run 2 in **both**
builds in the reverse-order and six-scene passes. The sequence difference
did not recur there. These measurements do not establish its cause.

The [headless catalog](visual.csv) is separate from the LoomDesktop recordings.
All 152 PNGs (18,648,687 bytes) matched byte for byte. The CSV lists the
file size and SHA-256 for both sides of each comparison. Three of four
invariants passed on both revisions. `translating_a_scene_translates_its_pixels`
failed identically on the clean baseline and candidate: gradients at 1.25×
had 26 differing pixels (max 3), and at 2× had 18 (max 4). The translation
test compares two positions within a build. The catalog compares builds.
In each clean production checkout, use the CJK font pinned by
`crates/gpui_visual_tests/fonts/fetch-cjk-font.sh`, then run:

```powershell
cargo test --locked -p gpui_renderer_d3d11 --all-features --lib -- --test-threads=1
cargo test --locked -p gpui_platform --features test-support --test renderer -- --test-threads=1
cargo test --locked -p gpui_visual_tests --features test-support --release --test invariants -- --test-threads=1
cargo run --locked -p gpui_visual_tests --features test-support --release --bin render_scenes -- --out target/atlas-visual
```

For a negative control I put only the new test code on `a69089a71`.
The three affected D3D11 tests failed at their initial allocation checks:
262,144 rather than 65,536 bytes for the short R8 page and 1,048,576 rather
than 262,144 for both four-byte checks. The other 26 tests passed. These
failures describe the cost of a small first tile, not a tall SVG. A first
256×256 SVG still needs its full 512×512 page.

## Separate, uninstrumented desktop runs

[34 scenes](desktop.csv), then [12 scenes again](desktop-repeat.csv), on
Microsoft Basic Render Driver (WARP). Each run starts a fresh process, with
120 requested frames. Odd pairs run baseline first, even pairs candidate
first. The same executable loads one DLL at a time. Neither timed DLL has
the readback, descriptor inspection or memory sampling hooks.

`commit.py` puts the child in a new Windows Job Object just after launch and
reads `JobObjectExtendedLimitInformation.PeakProcessMemoryUsed` after exit.
This is peak commit while in the job. LoomDesktop's own `peakMegabytes` is
the process-lifetime `PeakWorkingSetSize`. Committed pages need not be resident.
`p95_ms` is the nearest-rank p95 of that process's `frameMs` values. The
summary takes a median per build per scene, then a geometric mean of the
candidate/baseline ratios. Pair counts compare individual matched processes.

| Geometric mean of scene ratios | 34 scenes, four pairs | 12 scenes, eight new pairs |
|:--|--:|--:|
| Job peak process commit | -3.00% (123/136 lower) | -3.15% (85/96 lower) |
| Peak working set | +0.07% (61/136 lower) | +0.02% (48/96 lower) |
| Process cycles / frame | +0.07% (74/136 lower) | -0.25% (55/96 lower) |
| Process CPU time / frame | +2.17% (65/136 lower) | +0.78% (49/96 lower) |
| Callback p95 | -0.02% (63/136 lower) | -0.61% (49/96 lower) |
| Elapsed time | -0.06% (75/136 lower) | -0.00% (43/96 lower) |

In the 34-scene run the median peak commit difference was −1.236 MiB.
33 scene medians fell and `sidebar-drag-reflow` rose by 0.027 MiB.
Peak working set went up by a median 0.065 MiB. Only 15 of 34 scene
medians fell. There is no consistent working-set reduction. These paced
desktop measurements also do not show a general speedup. For instance,
the callback p95 in `chat-selection` rose from 1.340 to 1.446 ms and
process cycles per frame in `chatlist-live` rose by 3.46% in the first run.

## Cold allocation and refill

[WARP](stress-warp.csv) and [GeForce RTX 5060](stress-gpu.csv). Each of eight
alternating pairs starts two fresh processes. For each workload and mode the
bench discards three warmups and records twenty iterations per process.
`cold` releases all keys before the iteration; `refill` retains the first
one. A refill can reuse an already grown page. Each case verifies the expected
number of misses, a second lookup of every key, every sampled tile's pixels,
and that releasing all keys frees every page. `stress.py` and `results.py`
also require identical page counts across builds for every iteration.

`upload_ns` times the insertion loop, including page creation, any growth and
driver calls. `cycles` uses `QueryThreadCycleTime` for that thread. `drained_ns`
includes an empty render and synchronous readback after the loop. The pixel
and cache checks are outside all three intervals. Each table entry is the
median of the eight process medians. The percentages use unrounded times.

| Upload, µs | WARP cold | WARP refill | RTX cold | RTX refill |
|:--|--:|--:|--:|--:|
| `text` | 211.45 → 316.77 (+49.8%) | 142.62 → 144.60 (+1.4%) | 569.85 → 606.58 (+6.4%) | 507.38 → 513.30 (+1.2%) |
| `emoji` | 114.42 → 93.03 (-18.7%) | 51.05 → 51.48 (+0.8%) | 183.78 → 189.35 (+3.0%) | 88.62 → 87.72 (-1.0%) |
| `one-svg` | 61.35 → 63.00 (+2.7%) | 1.15 → 1.18 (+2.2%) | 92.55 → 17.57 (-81.0%) | 0.80 → 0.80 (+0.0%) |
| `cross-row-128` | 90.17 → 172.05 (+90.8%) | 6.45 → 6.72 (+4.3%) | 37.77 → 52.75 (+39.6%) | 5.60 → 5.53 (-1.3%) |
| `overflow` | 221.25 → 224.10 (+1.3%) | 164.88 → 169.40 (+2.7%) | 129.47 → 130.97 (+1.2%) | 112.92 → 113.83 (+0.8%) |
| `mask` | 291.90 → 391.23 (+34.0%) | 263.80 → 264.20 (+0.2%) | 284.90 → 241.75 (-15.1%) | 168.68 → 169.43 (+0.4%) |
| `large-mask` | 333.80 → 338.95 (+1.5%) | 282.25 → 282.15 (-0.0%) | 75.67 → 75.15 (-0.7%) | 61.60 → 62.08 (+0.8%) |
| `boundary` | 420.40 → 530.35 (+26.2%) | 365.95 → 379.52 (+3.7%) | 249.30 → 298.05 (+19.6%) | 230.30 → 233.93 (+1.6%) |
| `mixed` | 707.35 → 807.08 (+14.1%) | 633.52 → 634.85 (+0.2%) | 843.88 → 905.85 (+7.3%) | 828.62 → 863.00 (+4.1%) |
| `full` | 2450.45 → 2675.57 (+9.2%) | 2332.18 → 2348.90 (+0.7%) | 6914.88 → 7051.25 (+2.0%) | 6987.82 → 6952.55 (-0.5%) |
| `multi` | 3509.18 → 3662.57 (+4.4%) | 3408.18 → 3441.15 (+1.0%) | 5912.40 → 5905.35 (-0.1%) | 5891.65 → 5927.98 (+0.6%) |
| `dedicated` | 97.95 → 95.60 (-2.4%) | 75.55 → 73.67 (-2.5%) | 349.43 → 349.45 (+0.0%) | 264.15 → 264.18 (+0.0%) |

The change trades first-use time for lower memory on small pages. WARP's
first `cross-row-128` upload grew from 90 to 172 µs, and `text` from 211 to
317 µs. The corresponding RTX changes were 38 to 53 µs and 570 to 607 µs.
All eight pairs were slower in each of these four comparisons. Keeping a
key alive avoids a second promotion on refill. A 256×256 SVG bypasses the
short stage entirely; the RTX timing difference in `one-svg` cannot be
attributed to a smaller texture. These are isolated workloads, not frame
times or reference-machine arena results.

## Reproduction

Windows 11 x64 build 26300, Intel Core i5-10400F, Microsoft Basic Render Driver and
NVIDIA GeForce RTX 5060 (32.0.16.1714). Rust 1.100.0 MSVC, Swift 6.2.3. The fixed Loom revision is
the workload host. Both builds use the local GPUI source in `gpui-measure`.
The only Swift change disables the two `LOOM_CAPTURE` guards for the timed
host ABI. `LOOM_HOST_CAPTURE=1` still includes the benchmark entry point.
Run in a fresh directory in PowerShell with Swift and the Windows SDK on PATH:

```powershell
git clone https://github.com/Stolasbaby/gpui.git gpui-measure
git clone https://github.com/TelegramMessenger/Loom.git Loom-warp
git -C Loom-warp checkout --detach 0f9d6934cb4f8069aa366c4fb988f11cc0f71d9c
Set-Location gpui-measure
git checkout --detach origin/bench/atlas-rebase-471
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
$d = 'target/atlas/rebase'
python atlas-probe/build.py before
if ($LASTEXITCODE) { throw 'Host build failed' }
Copy-Item target/release/loom_gpui.dll.lib $d/before/loom_gpui.lib
$env:LOOM_HOST_LIBRARY = (Resolve-Path $d/before).Path
$env:LOOM_HOST_CAPTURE = '1'
swift build --package-path ../Loom-warp/Devkit/desktop -c release --product LoomDesktop
if ($LASTEXITCODE) { throw 'LoomDesktop build failed' }
python atlas-probe/build.py snapshot-before --capture
python atlas-probe/build.py stress-before --stress
python atlas-probe/candidate.py ee95298948d601f2156776686f289d41326fcc91
if ($LASTEXITCODE) { throw 'Check the baseline and candidate revisions' }
python atlas-probe/build.py after
python atlas-probe/build.py snapshot-after --capture
python atlas-probe/build.py stress-after --stress
```

`build.py` checks for `test-support` in the feature graph. It uses Cargo
Release with debug info and LTO off, 16 codegen units. The timed hosts use
`desktop`; diagnostic hosts add `gpui_platform/bench-support`. The standalone
bench uses `bench-support`. `candidate.py` checks the parent and installs
the PR atlas source with the same probe include, adjusting the one SRV field
access. The other production files in the PR are a test and a release note.

Keep `loom_gpui.dll` out of the folder containing `LoomDesktop.exe`; the
launcher prepends the selected host folder to `PATH` for each child. Run
one batch at a time. Outputs must be fresh. Each desktop or stress batch has
a 270-second limit. The four full recordings take several GiB each.

```powershell
python atlas-probe/desktop.py warp-baseline --capture snapshot-before --references warp-before --frames 60
python atlas-probe/desktop.py warp-candidate --capture snapshot-after --references warp-after --frames 60
python atlas-probe/desktop.py gpu-baseline --capture snapshot-before --references gpu-before --frames 60 --hardware
python atlas-probe/desktop.py gpu-candidate --capture snapshot-after --references gpu-after --frames 60 --hardware
python atlas-probe/frames.py $d/warp-before $d/warp-after --save $d/frames-warp.csv
python atlas-probe/streams.py $d/gpu-before $d/gpu-after --save $d/first-gpu-streams.csv
python atlas-probe/results.py $d/warp-baseline/results.csv $d/warp-candidate/results.csv $d/gpu-baseline/results.csv $d/gpu-candidate/results.csv --streams $d --independent-gpu $d/first-gpu-streams.csv
python atlas-probe/desktop.py reverse-gpu-after --hardware --frames 60 --capture snapshot-after --references reverse-refs-after
python atlas-probe/desktop.py reverse-gpu-before --hardware --frames 60 --capture snapshot-before --references reverse-refs-before
New-Item -ItemType Directory $d/reverse
python atlas-probe/frames.py $d/reverse-refs-before $d/reverse-refs-after --save $d/reverse/frames-gpu.csv
python atlas-probe/results.py $d/reverse-gpu-before/results.csv $d/reverse-gpu-after/results.csv --streams $d/reverse
$subset = 'chat-rich-text','emoji-picker-fling','everything-window','media-viewer-morph','nested-cards','profile-parallax'
python atlas-probe/desktop.py repeat-gpu-candidate $subset --hardware --frames 120 --capture snapshot-after --references repeat-gpu-after
python atlas-probe/desktop.py repeat-gpu-baseline $subset --hardware --frames 120 --capture snapshot-before --references repeat-gpu-before
New-Item -ItemType Directory $d/repeat
python atlas-probe/frames.py $d/repeat-gpu-before $d/repeat-gpu-after --save $d/repeat/frames-gpu.csv
python atlas-probe/results.py $d/repeat-gpu-baseline/results.csv $d/repeat-gpu-candidate/results.csv --streams $d/repeat
python atlas-probe/stress.py stress-warp --pairs 8 --rounds 20
python atlas-probe/stress.py stress-gpu --pairs 8 --rounds 20 --hardware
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

### SHA-256 of local builds and lockfiles

Paths, line endings and toolchains can affect the hashes.

```text
161d8b89f187b7d173ca734759d0df055f5157a3c2eb7eed37c883457904ff5c  LoomDesktop.exe
9a0da19fa401675e0783e27a04d47043718a32ef0dad64f87fa1be95d8142a2d  Devkit/gpui/Cargo.lock
a4e7f8077a26c4950f58805b8fd40d0988117768a0845a676189b92cc4dd3dc4  GPUI Cargo.lock
f05e2fc0c5e88396daa5d590575759766eb246fd0da305d3b07c9d63db175f2d  before/loom_gpui.dll
3e708f9a3e93ab1293dc3f7f67dc4826bbc263020c5db5bd2769221801f6e4eb  after/loom_gpui.dll
fc6fdaf81cc160f8e9f00401b13d1483ca8f8085cb9213c03d8bfe8f4bb4ae1a  snapshot-before/loom_gpui.dll
241848a94847bd4bf92ea4ccbf74b7d323843f25c4d83f8e208ce01f997c07e0  snapshot-after/loom_gpui.dll
28c7f7f4856da9d91ef7d4762df4d59e05054dd39104511622177a0054e237c2  stress-before/atlas_pages.exe
f56a97e8dbff92be5bbd60862955e1cb77b60d812107941a048b00aa39ca76e1  stress-after/atlas_pages.exe
```

### Error injection

Use the [test-only patch](fail-view.diff) in a separate clean checkout of
`ee9529894` with the measurement checkout next to it. It injects failure
after successful texture creation and before SRV creation, both during
growth and while reusing a released index.

```powershell
git apply ../gpui-measure/atlas-probe/fail-view.diff
cargo test --locked --release -p gpui_renderer_d3d11 --all-features --lib incomplete_upload_does_not_grow -- --test-threads=1
```

The injected failure preserved the old SRV, live allocation count, byte count
and pending changes. The retry used the expected shelf and the released
index. Removing the rollback in this checkout failed the live count check
(3 instead of 2). Removing `CopySubresourceRegion` failed the unmodified
`growing_the_glyph_atlas_preserves_recorded_sprites` test at `partial == image`.
