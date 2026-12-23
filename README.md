# Hover clipping over a cached, animated SVG

The panel only clips its cached child while the pointer is over the blue area. The SVG moves 192 logical pixels in one second. All comparisons hold the animation at 500 ms. For each transition, `replay_clip.rs` captures the first frame, delivers pending next-frame notifications, and captures the settled frame. It then forces a full app repaint in the same state as a reference. The fresh hovered frame hides the yellow square; leaving hover restores it.

![Pointer enters the panel (top) and leaves it (bottom), after the scheduled callbacks](comparison.png)

`pixels.csv` counts differing RGBA pixels against the fresh reference both before and after delivering those callbacks. `captures.zip` contains the original PNGs and console CSVs for `compare-replay.py`. Extract it beside the script to check the supplied captures without building GPUI. The comparison image shows identical crops of the 2× captures; the script compares the entire images.

The revisions are [32c35f9e6](https://github.com/TelegramMessenger/gpui/commit/32c35f9e6c18bb722b05553cb106724d9c4ac6f8) and [4a1b8dbb3](https://github.com/Stolasbaby/gpui/commit/4a1b8dbb325b5512578744c1f16a6ac19667b278). In two disposable GPUI checkouts, on the base and with the fix, copy `replay_clip.rs` to `crates/gpui_visual_tests/examples/` and apply `headless-partial.diff` to enable testing the partial renderer. Build with an x64 Windows MSVC environment:

```powershell
git apply path/to/headless-partial.diff
bash crates/gpui_visual_tests/fonts/fetch-cjk-font.sh
cargo build --locked -p gpui_visual_tests --features test-support --example replay_clip
$exe = 'target/debug/examples/replay_clip.exe'
$root = 'path/to/evidence'
$rev = 'before'  # then 'after' with the fix
Remove-Item Env:GPUI_REPLAY_PARTIAL -ErrorAction SilentlyContinue
& $exe "$root/$rev-full" | Set-Content -Encoding ascii "$root/$rev-full.csv"
$env:GPUI_REPLAY_PARTIAL = '1'
& $exe "$root/$rev-partial" | Set-Content -Encoding ascii "$root/$rev-partial.csv"
```

Run `python path/to/compare-replay.py` with Pillow after both builds. It checks the exact RGBA pixels at 1×, 1.25×, 1.5× and 2×, with the production full renderer and with `render_changes` on a single persistent offscreen target. The partial seam is only for this fixture. Neither capture path presents a swap chain. The fixture uses no external fonts or art.

`clip-audit.rs` is a separate GPUI test for nested caches and fractional clip edges. Copy it next to `crates/gpui/src/window.rs`. Add `include!("clip-audit.rs");` inside that file's `mod tests`, then run `cargo test --locked --release -p gpui --lib cached_ancestor_clip_toggle_matches_full_paint -- --nocapture`. It compares 144 cached hover transitions to fresh paints across both axes, independently and together.
