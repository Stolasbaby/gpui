//! Hover a panel over a cached animated SVG, then compare with a forced repaint.
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use image::RgbaImage;
use std::{path::PathBuf, sync::Arc, time::Duration};

struct Icon;
impl Render for Icon {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(
            svg()
                .size(px(64.))
                .text_color(rgb(0xffc048))
                .data(br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64"/></svg>"#)
                .with_timed_transformation(TimedTransformation::new(Duration::from_secs(1)).to(
                    Transformation::translate(point(px(192.), px(0.))),
                )),
        )
    }
}

struct Panel(Entity<Icon>);
impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0x182032)).child(
            div()
                .absolute()
                .top(px(48.))
                .left(px(48.))
                .w(px(176.))
                .h(px(64.))
                .overflow_hidden()
                .bg(rgb(0x273447))
                .child(
                    div()
                        .size(px(64.))
                        .bg(rgb(0x4277bd))
                        .hover(|style| style.overflow_hidden())
                        .child(
                            self.0
                                .clone()
                                .cached(StyleRefinement::default().size(px(64.))),
                        ),
                ),
        )
    }
}

fn different_pixels(a: &RgbaImage, b: &RgbaImage) -> usize {
    assert_eq!(a.dimensions(), b.dimensions());
    a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count()
}

fn main() -> Result<()> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("missing output directory")?,
    );
    std::fs::create_dir_all(&path)?;
    println!("scale,direction,callbacks,first_vs_fresh,settled_vs_fresh");
    for scale in [1., 1.25, 1.5, 2.] {
        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let panel = cx.open_window(size(px(272.), px(160.)), |_, cx| {
            cx.new(|cx| Panel(cx.new(|_| Icon)))
        })?;
        let window = panel.into();
        cx.simulate_window_scale_factor_change(window, scale);
        cx.run_until_parked();
        cx.update_window(window, |_, w, cx| {
            w.refresh();
            w.draw(cx).clear(cx)
        })?;
        cx.advance_clock(Duration::from_millis(500));
        cx.update_window(window, |_, w, cx| w.draw(cx).clear(cx))?;
        let capture = |cx: &mut HeadlessAppContext, label: &str| -> Result<RgbaImage> {
            let bgra = cx.capture_screenshot(window)?;
            let sz = bgra.size();
            let rgba =
                RgbaImage::from_raw_bgra(sz.width.into(), sz.height.into(), bgra.into_bytes())
                    .context("invalid screenshot size")?;
            rgba.save(path.join(format!("{scale}x-{label}.png")))?;
            Ok(rgba)
        };
        let idle = capture(&mut cx, "idle")?;
        for (direction, x) in [("enter", 64.), ("leave", 16.)] {
            cx.update_window(window, |_, w, cx| {
                w.dispatch_mouse_move(point(px(x), px(64.)), cx)
            })?;
            cx.run_until_parked();
            let first = capture(&mut cx, &format!("{direction}-first"))?;
            let callbacks = cx.update_window(window, |_, w, cx| w.simulate_next_frame(cx))?;
            cx.run_until_parked();
            let settled = capture(&mut cx, direction)?;
            cx.update_window(window, |_, w, cx| {
                w.refresh();
                w.draw(cx).clear(cx)
            })?;
            let fresh = capture(&mut cx, &format!("{direction}-fresh"))?;
            ensure!(
                (different_pixels(&idle, &fresh) > 0) == (direction == "enter"),
                "force-repaint reference did not track the hover state at {scale}x"
            );
            println!(
                "{scale},{direction},{callbacks},{},{}",
                different_pixels(&first, &fresh),
                different_pixels(&settled, &fresh),
            );
        }
    }
    Ok(())
}
