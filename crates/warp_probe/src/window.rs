use super::{Renderer, bounds, quad};
use anyhow::{Result, ensure};
use gpui::{ContentMask, DevicePixels, Scene, Underline, WindowBackgroundAppearance, hsla, size};
use gpui_renderer_d3d11::{D3D11Session, FontRenderingParams};
use windows::{
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
    core::w,
};

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this thread owns the window and its renderer has been dropped.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn scene(tick: i32, w: f32, h: f32) -> Scene {
    let mut s = Scene::default();
    let d = (tick % 32 - 16).abs() as f32 * 2.5;
    let ink = hsla(0.6, 0.4, 0.86, 0.7);
    s.insert_primitive(quad(0., 0., w, h, 0., hsla(0.6, 0.5, 0.16, 0.9)));
    for row in 0..6 {
        let y = 15. + row as f32 * 66.;
        let mut card = quad(16., y, w - 32., 54., 14., hsla(0.58, 0.5, 0.24, 1.));
        if row % 2 == 0 {
            card.corner_curve = gpui::CornerCurve::Continuous;
            card.border_color = ink;
            card.border_widths = gpui::Edges::all(1.25.into());
        }
        s.insert_primitive(card);
        s.insert_primitive(quad(90., y + 12., w * 0.33, 9., 4., ink));
        s.insert_primitive(quad(90., y + 32., w * 0.47, 6., 3., ink.opacity(0.6)));
    }
    s.insert_primitive(quad(
        25. + d,
        23.,
        36.,
        36.,
        18.,
        hsla(0.43, 0.82, 0.61, 0.85),
    ));
    if tick % 17 < 12 {
        s.insert_primitive(quad(
            w - 72. - d,
            h - 58.,
            36.,
            36.,
            18.,
            hsla(0.1, 0.9, 0.61, 0.7),
        ));
    }
    let b = bounds(w - 190. - d, h - 24., 134., 8.);
    s.insert_primitive(Underline {
        order: 0,
        bounds: b,
        content_mask: ContentMask { bounds: b },
        color: ink,
        thickness: 1.5.into(),
        wave_thickness: 1.5.into(),
        wavy: true.into(),
    });
    s.finish();
    s
}

pub(super) fn run() -> Result<()> {
    for composition in [false, true] {
        // SAFETY: STATIC is a built-in class. The window lives on this thread only, and
        // the title and class name are static UTF-16 literals.
        let window = Window(unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("GPUI WARP check"),
                WS_POPUP,
                40,
                40,
                720,
                420,
                None,
                None,
                None,
                None,
            )?
        });
        let hwnd = window.0;
        let session = D3D11Session::new(!composition)?;
        let params = FontRenderingParams {
            gamma_ratios: gpui::get_gamma_correction_ratios(1.8),
            grayscale_enhanced_contrast: 0.5,
            subpixel_enhanced_contrast: 0.5,
            is_bgr: false,
        };
        let mut renderer = session.create_renderer(hwnd, params)?;
        let specs = renderer.gpu_specs()?;
        ensure!(specs.is_software_emulated == std::env::var_os("PROBE_HARDWARE").is_none());
        let mut reference = Renderer::new()?;
        for tick in 0..120 {
            let (w, h) = if tick < 60 { (720, 420) } else { (760, 444) };
            if tick % 60 == 0 {
                // SAFETY: this process owns hwnd and the dimensions are positive.
                unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        40,
                        40,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
                    )?;
                }
                let dimensions = size(DevicePixels(w), DevicePixels(h));
                renderer.resize(dimensions);
                reference.prepare(dimensions)?;
            }
            // SAFETY: drain messages for this example's window, on its own thread.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            let (appearance, clear) = if tick % 60 < 30 {
                (WindowBackgroundAppearance::Opaque, [1.; 4])
            } else {
                (WindowBackgroundAppearance::Transparent, [0.; 4])
            };
            let scene = scene(tick, w as f32, h as f32);
            let actual = renderer.snapshot_and_present(&scene, appearance)?;
            let expected = reference.window_reference(&scene, clear)?;
            ensure!(
                actual == expected,
                "mismatch before Present, DirectComposition={composition} tick={tick}"
            );
            if tick == 72 {
                std::fs::write(
                    format!("target/window-{composition}.bgra"),
                    actual.as_bytes(),
                )?;
            }
        }
        println!(
            "{}, DirectComposition={composition}: 120/120 frames matched",
            specs.device_name
        );
    }
    Ok(())
}
