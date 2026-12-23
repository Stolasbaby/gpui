# D3D11 partial redraw: Windows reproduction

Use a Windows desktop with MSVC, the Windows SDK (including `fxc`), Rust and a D3D11 GPU. The software run also needs a DXGI adapter with `DXGI_ADAPTER_FLAG_SOFTWARE`. Keep the display scale and toolchain fixed across revisions.

Recorded on Windows 11 x64 (build 26300), Rust 1.100.0 MSVC, NVIDIA GeForce RTX 5060 (32.0.16.1714) and Microsoft Basic Render Driver. `gpu` and `warp` in the CSV refer to those two adapters, respectively.

- Base: `7f73dec971bfbb0be7742f8819d113a6368c4b44`
- Candidate: `187ec99cfa8d6983bfc96e7e52dd9f4844cf5d3b`

## Regression tests

Run from the uninstrumented PR checkout in PowerShell:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target/windows-cargo'
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_LTO = 'false'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
$test = @('test', '--release', '--locked', '-j', '2')
cargo @test -p gpui_renderer_d3d11 --all-features -- --test-threads=1
cargo @test -p gpui_platform --features test-support --test renderer -- --test-threads=1
cargo @test -p gpui_platform --features test-support --test native -- refresh_in_a_frame_redraws_before_the_follow_up --test-threads=1
$win = @('-p','gpui_platform_windows','--no-default-features','--features','d3d11,bench-support','--lib')
cargo @test @win -- --exact window::tests::a_scene_the_window_shows_is_not_presented_again --test-threads=1
```

## Window probe

Run the block below once on the base and once on the candidate. Use clean, disposable checkouts. Set the variables above from each checkout and place this folder in `target/pr-evidence` there. The diagnostic patch applies to both revisions. It is separate from the proposed change.

```powershell
$patch = 'target/pr-evidence/present.patch'
git apply --check $patch
git apply $patch
$probe = @('--config','profile.release.package.gpui_renderer_d3d11.codegen-units=15',
           '--config','profile.release.package.gpui_platform_windows.codegen-units=15')
$case = @('--','--exact','window::tests::present_small_updates','--nocapture','--test-threads=1')
Remove-Item Env:GPUI_DISABLE_DIRECT_COMPOSITION,Env:PROBE_WARP -ErrorAction SilentlyContinue
cargo @test @win @probe @case
$env:PROBE_WARP = '1'
cargo @test @win @probe @case
Remove-Item Env:PROBE_WARP
git apply -R $patch
```

Each run must report one passing test, the expected adapter (`software=false` then `true`) and 68 `pixels=match` lines. The probe filters adapter enumeration for WARP. It never sets the renderer's software flag. `bench-support` provides the D3D11 queries and readback; the probe runs without `test-support`.

`inspect_window_on` opens a hidden HWND. Two 2×2 markers cycle through three colors above 4,096 static quads. For each frame the probe reads the swap chain's BGRA buffer before `Present` and compares every byte with an independent full render on a second device. Compare `bgra` fingerprints between revisions on the same adapter. The fingerprints depend on window size and Rust version. The green frames already differ between the two adapters on the base revision.

The test requires `Presented` and then `Unchanged` for an immediate repeat. The latter checks presentation: `draw` discards the previous record and stores a new one only after DXGI `Present` returns `S_OK` and `PaintedFrame::record` succeeds. This checks swap-chain presentation, not physical scan-out.

`results.csv` groups consecutive frames (one-based, inclusive). Upload is the payload of the window's quad `StructuredBuffer::write`. Capacity is the buffer's element capacity times `size_of::<Quad>()`. VS and PS count vertex and pixel shader invocations during `render`, excluding readback and the reference render. Counts can vary by driver. The probe synchronizes the GPU and does not measure frame time or process memory.
