use std::time::Instant;

mod window;

use anyhow::{Context, Result, ensure};
use gpui::{
    AtlasKey, AtlasTile, Bounds, ContentMask, Corners, DevicePixels, Hsla, ImageId,
    PlatformHeadlessRenderer, PolychromeSprite, Quad, RenderImageParams, ScaledPixels, Scene, hsla,
    point, size,
};
use gpui_renderer_d3d11::D3D11HeadlessRenderer as Renderer;
use windows::Win32::System::{
    Threading::GetCurrentProcess, WindowsProgramming::QueryProcessCycleTime,
};

const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;
const CASES: [&str; 10] = [
    "single",
    "progress",
    "scroll",
    "full",
    "cards",
    "borders",
    "overlay",
    "circles",
    "rectangles",
    "translucent",
];

fn cycles() -> Result<u64> {
    let mut count = 0;
    // SAFETY: the process pseudo-handle and output slot are valid for the call.
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut count)? };
    Ok(count)
}

fn tile(renderer: &Renderer) -> Result<AtlasTile> {
    let bytes: Vec<_> = (0..32 * 32)
        .flat_map(|i| [i as u8, 130, (i / 8) as u8, 255])
        .collect();
    let key = AtlasKey::Image(RenderImageParams {
        image_id: ImageId(1),
        frame_index: 0,
    });
    renderer
        .sprite_atlas()
        .get_or_insert_with(key, &mut || {
            Ok(Some((
                size(DevicePixels(32), DevicePixels(32)),
                bytes.as_slice().into(),
            )))
        })?
        .context("no space for the image")
}

fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
    Bounds {
        origin: point(x.into(), y.into()),
        size: size(w.into(), h.into()),
    }
}

fn quad(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Hsla) -> Quad {
    let bounds = bounds(x, y, w, h);
    Quad {
        bounds,
        content_mask: ContentMask { bounds },
        background: color.into(),
        corner_radii: Corners::all(radius.into()),
        ..Quad::default()
    }
}

fn frame(case: &str, tick: usize, tile: AtlasTile) -> Scene {
    let mut s = Scene::default();
    let t = tick as f32;
    let d = (t - 30.0).abs();
    let pulse = hsla(0.54, 0.78, 0.44 + d * 0.01, 0.84);
    let base = hsla(0.59, 0.39, 0.13, 1.0);
    let panel = hsla(0.59, 0.45, 0.23, 1.0);
    let ink = hsla(0.57, 0.22, 0.84, 0.8);
    if matches!(
        case,
        "cards" | "borders" | "overlay" | "circles" | "rectangles" | "translucent"
    ) {
        s.insert_primitive(quad(0., 0., 1920., 1080., 0., base));
        let (columns, rows, w, h) = if case == "circles" {
            (30, 18, 64., 64.)
        } else {
            (5, 6, 384., 222.)
        };
        for y in 0..rows {
            for x in 0..columns {
                let r = match case {
                    "rectangles" | "borders" => 0.,
                    "circles" => 28.,
                    _ => 18.,
                };
                let color = if case == "translucent" { ink } else { panel };
                let mut item = quad(
                    x as f32 * w + 4.,
                    y as f32 * h - 1.25 * t + 4.,
                    w - 8.,
                    h - 8.,
                    r,
                    color,
                );
                if case == "borders" {
                    item.border_widths = gpui::Edges::all(2.25.into());
                    item.border_color = ink;
                }
                if x % 2 == 0 {
                    item.corner_curve = gpui::CornerCurve::Continuous;
                }
                s.insert_primitive(item);
            }
        }
        if case == "overlay" {
            s.insert_primitive(quad(120. + d, 68., 1600., 930., 24., base));
            s.insert_primitive(quad(152. + d, 132., 300., 58., 15., pulse));
        }
        s.finish();
        return s;
    }
    s.insert_primitive(quad(
        0.,
        0.,
        1920.,
        1080.,
        0.,
        if case == "full" { pulse } else { base },
    ));
    s.insert_primitive(quad(0., 0., 400., 1080., 0., panel));
    for row in 0..16 {
        let y = 12. + row as f32 * 68.;
        let bounds = bounds(14., y, 45., 45.);
        s.insert_primitive(PolychromeSprite {
            order: 0,
            corner_curve: Default::default(),
            pad: 0,
            tile,
            grayscale: false.into(),
            opacity: 1.,
            bounds,
            content_mask: ContentMask { bounds },
            corner_radii: Corners::all(22.5.into()),
        });
        s.insert_primitive(quad(76., y + 4., 160., 9., 4., ink));
        s.insert_primitive(quad(76., y + 26., 260., 8., 4., ink.opacity(0.58)));
    }
    for row in 0..12 {
        let x = if row % 2 == 0 { 460. } else { 1060. };
        let y = 8. + row as f32 * 96. - if case == "scroll" { t * 1.5 } else { 0. };
        s.insert_primitive(quad(x, y, 790., 84., 15., panel));
        for line in 0..3 {
            s.insert_primitive(quad(
                x + 18.,
                y + 12. + line as f32 * 21.,
                640. - line as f32 * 112.,
                10.,
                4.,
                ink,
            ));
        }
    }
    match case {
        "single" | "progress" => {
            s.insert_primitive(quad(85., 53., 15. + t * 4., 5., 2., pulse));
            if case == "progress" {
                s.insert_primitive(quad(1510., 1045., 25. + d * 9., 6., 3., pulse));
            }
        }
        "scroll" | "full" => (),
        _ => unreachable!(),
    }
    s.finish();
    s
}

fn compare(
    active: &Renderer,
    full: &mut Renderer,
    scene: &Scene,
    case: &str,
    index: usize,
) -> Result<()> {
    let actual = active.pixels()?;
    let expected = full.reference(scene)?;
    if actual != expected {
        let pixel = actual
            .pixels()
            .iter()
            .zip(expected.pixels())
            .position(|(a, b)| a != b)
            .context("image size mismatch")?;
        anyhow::bail!(
            "{case} frame {index} differs at ({},{}): {:?} vs {:?}",
            pixel % WIDTH as usize,
            pixel / WIDTH as usize,
            actual.pixels()[pixel],
            expected.pixels()[pixel]
        );
    }
    Ok(())
}

// Hardware windows render full frames. Use the headless renderer's timestamp
// and pipeline-statistics queries rather than timing CPU command submission.
fn hardware(warmup: usize, frames: usize) -> Result<()> {
    ensure!(std::env::var_os("PROBE_HARDWARE").is_some());
    let [mut renderer, _, _, mut reference] = Renderer::ring()?;
    let dimensions = size(DevicePixels(WIDTH), DevicePixels(HEIGHT));
    renderer.prepare(dimensions)?;
    reference.prepare(dimensions)?;
    let sprite = tile(&renderer)?;
    ensure!(sprite == tile(&reference)?);
    println!("scene,frames,gpu_median_us,gpu_p95_us,vertices_per_frame,fragments_per_frame");
    for case in CASES {
        let scenes: Vec<_> = (0..60).map(|i| frame(case, i, sprite)).collect();
        for i in 0..warmup {
            renderer.render_scene(&scenes[i % scenes.len()], dimensions)?;
        }
        renderer.take_gpu_stats()?;
        for i in 0..frames {
            renderer.render_scene(&scenes[i % scenes.len()], dimensions)?;
        }
        let mut stats = renderer.take_gpu_stats()?;
        ensure!(stats.frame_times.len() == frames, "disjoint GPU timestamp");
        ensure!(stats.vertex_shader_invocations.len() == frames);
        ensure!(stats.fragment_shader_invocations.len() == frames);
        compare(
            &renderer,
            &mut reference,
            &scenes[(frames - 1) % scenes.len()],
            case,
            frames - 1,
        )?;
        stats.frame_times.sort_unstable();
        let us = |i: usize| stats.frame_times[i].as_secs_f64() * 1e6;
        let median = (us((frames - 1) / 2) + us(frames / 2)) * 0.5;
        let p95 = us((frames * 95).div_ceil(100) - 1);
        let mean = |v: &[u64]| v.iter().sum::<u64>() as f64 / frames as f64;
        println!(
            "{case},{frames},{median:.4},{p95:.4},{:.2},{:.2}",
            mean(&stats.vertex_shader_invocations),
            mean(&stats.fragment_shader_invocations)
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mode = std::env::args()
        .nth(1)
        .context("smoke | quick | verify | measure | window")?;
    let (warmup, count, verify) = match mode.as_str() {
        "gpu-smoke" => return hardware(4, 6),
        "gpu-quick" => return hardware(30, 60),
        "gpu" => return hardware(240, 600),
        "window" => return window::run(),
        "smoke" => (4, 6, true),
        "quick" => (8, 30, false),
        "verify" => (0, 120, true),
        "measure" => (30, 120, false),
        _ => anyhow::bail!("unknown mode"),
    };
    let mut ring = Renderer::ring()?;
    for renderer in &mut ring {
        renderer.prepare(size(DevicePixels(WIDTH), DevicePixels(HEIGHT)))?;
    }
    let [mut active, r1, r2, mut full] = ring;
    let mut spares = [r1, r2];
    let sprite = tile(&active)?;
    ensure!(tile(&full)? == sprite);
    let mut cursor = 0;
    println!("scene,frames,mcycles_per_frame,ms_per_frame,checked");
    for case in CASES {
        let scenes: Vec<_> = (0..60).map(|i| frame(case, i, sprite)).collect();
        for i in 0..warmup {
            active.partial(&scenes[(60 - warmup + i) % 60], &mut spares[cursor % 2])?;
            cursor += 1;
        }
        active.sync()?;
        let start = cycles()?;
        let now = Instant::now();
        for i in 0..count {
            let scene = &scenes[i % 60];
            active.partial(scene, &mut spares[cursor % 2])?;
            cursor += 1;
            if verify {
                compare(&active, &mut full, scene, case, i)?;
            }
        }
        active.sync()?;
        let elapsed = now.elapsed().as_secs_f64() * 1000.;
        let spent = (cycles()? - start) as f64 / 1e6;
        if verify {
            println!("{case},{count},,,{count}");
        } else {
            compare(
                &active,
                &mut full,
                &scenes[(count - 1) % 60],
                case,
                count - 1,
            )?;
            println!(
                "{case},{count},{:.5},{:.5},1",
                spent / count as f64,
                elapsed / count as f64
            );
        }
    }
    Ok(())
}
