# D3D11 sparse redraw comparison (Windows only)

This branch contains the measurement fixture on top of `edb7bc5f`, not the
optimization. The adapter override is local to this branch. Use a separate
checkout and keep the same probe code on both builds.

```powershell
git clone --single-branch --branch bench/warp-sparse-damage https://github.com/Stolasbaby/gpui.git warp-check
cd warp-check
git fetch origin perf/warp-sparse-damage
$candidate = git rev-parse FETCH_HEAD
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_LTO = 'false'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
$tree = cargo tree --locked -p warp_probe -e normal,build,dev,features
if ($LASTEXITCODE -ne 0 -or $tree -match 'feature "test-support"') { throw 'Check the feature graph' }
cargo build --release --locked -p warp_probe
Copy-Item target/release/warp_probe.exe target/before.exe
git cherry-pick --no-commit $candidate
cargo build --release --locked -p warp_probe
Copy-Item target/release/warp_probe.exe target/after.exe
```

Run the binaries sequentially. Each mode is bounded; below, a process that
doesn't exit within four minutes is stopped. Close other CPU-intensive programs.

```powershell
function Probe($build, $mode) {
    $p = Start-Process "target/$build.exe" -ArgumentList $mode -NoNewWindow -PassThru
    if (!$p.WaitForExit(240000)) { $p.Kill(); throw 'Timeout' }
    if ($p.ExitCode -ne 0) { throw "Failed: $build $mode" }
}
foreach ($build in 'before','after') {
    foreach ($mode in 'smoke','quick','verify','window') { Probe $build $mode }
}
foreach ($i in 1..3) { Probe before measure; Probe after measure }
```

`measure` submits 30 warmup and 240 measured frames for each synthetic
1920x1080 scene. It calls `render_changes` with three rotating textures and
flushes each frame. A one-pixel staging copy and map drains the last frame at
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
