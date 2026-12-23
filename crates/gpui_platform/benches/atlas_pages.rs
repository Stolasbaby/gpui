//! Windows only. Exercise cold page growth and refill through PlatformAtlas.
use anyhow::{Context, Result};
use gpui::{
    AtlasKey, AtlasTextureKind as Kind, AtlasTile, Bounds, ContentMask, DevicePixels, FontId,
    GlyphId, MonochromeSprite, PlatformAtlas, PolychromeSprite, RenderGlyphParams, ScaledPixels,
    Scene, Size, SubpixelSprite, TransformationMatrix, point, size,
};
use std::{collections::HashSet, time::Instant};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThread() -> isize;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
}

fn cycles() -> u64 {
    let mut count = 0;
    // SAFETY: the pseudo handle is valid on this thread and count is writable.
    assert_ne!(
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut count) },
        0
    );
    count
}

struct Glyph {
    key: AtlasKey,
    dimensions: Size<DevicePixels>,
    bytes: Vec<u8>,
    expected: [u8; 4],
}

impl Glyph {
    fn new(kind: Kind, id: usize, (w, h): (i32, i32)) -> Self {
        let key = if kind == Kind::Monochrome {
            AtlasKey::Svg(gpui::RenderSvgParams {
                path: format!("svg-{id}").into(),
                size: size(DevicePixels(w), DevicePixels(h)),
            })
        } else {
            AtlasKey::Glyph(RenderGlyphParams {
                font_id: FontId(0),
                glyph_id: GlyphId(id as u32),
                font_size: gpui::px(16.),
                subpixel_variant: Default::default(),
                scale_factor: 1.,
                is_emoji: kind == Kind::Polychrome,
                subpixel_rendering: kind == Kind::Subpixel,
                dilation: 0,
            })
        };
        let v = (id as u8).wrapping_mul(73);
        let mask = if v % 5 == 1 { 0 } else { 255 };
        let expected = if kind == Kind::Polychrome {
            [v, v.wrapping_add(59), !v, 255]
        } else {
            [mask, mask, mask, 255]
        };
        let bytes = if kind == Kind::Monochrome {
            vec![mask; (w * h) as usize]
        } else {
            expected.repeat((w * h) as usize)
        };
        Self {
            key,
            dimensions: size(DevicePixels(w), DevicePixels(h)),
            bytes,
            expected,
        }
    }

    fn insert(&self, atlas: &dyn PlatformAtlas, misses: &mut usize) -> Result<AtlasTile> {
        atlas
            .get_or_insert_with(self.key.clone(), &mut || {
                *misses += 1;
                Ok(Some((self.dimensions, self.bytes.as_slice().into())))
            })?
            .context("missing tile")
    }
}

fn scene_for(tiles: &[AtlasTile], cols: usize) -> Scene {
    let mut scene = Scene::default();
    for (i, &tile) in tiles.iter().enumerate() {
        let bounds = Bounds {
            origin: point(
                ScaledPixels((i % cols * 4) as f32),
                ScaledPixels((i / cols * 4) as f32),
            ),
            size: size(ScaledPixels(4.), ScaledPixels(4.)),
        };
        let content_mask = ContentMask { bounds };
        match tile.texture_id.kind {
            Kind::Subpixel => scene.insert_primitive(SubpixelSprite {
                order: 0,
                pad: 0,
                tile,
                bounds,
                content_mask,
                color: gpui::white(),
                transformation: TransformationMatrix::unit(),
            }),
            Kind::Monochrome => scene.insert_primitive(MonochromeSprite {
                order: 0,
                animation: Default::default(),
                tile,
                bounds,
                content_mask,
                color: gpui::white(),
                transformation: TransformationMatrix::unit(),
            }),
            Kind::Polychrome => scene.insert_primitive(PolychromeSprite {
                order: 0,
                corner_curve: Default::default(),
                pad: 0,
                tile,
                grayscale: false.into(),
                opacity: 1.,
                bounds,
                content_mask,
                corner_radii: Default::default(),
            }),
        }
    }
    scene.finish();
    scene
}

fn main() -> Result<()> {
    let rounds: usize = std::env::args().nth(1).unwrap().parse()?;
    let mut renderer = gpui_platform::current_headless_renderer()?.context("needs D3D11")?;
    let atlas = renderer.sprite_atlas();
    let empty = Scene::default();
    println!("case,mode,round,count,pages,bytes,misses,cycles,upload_ns,drained_ns");
    for (name, kind, count, shapes) in [
        (
            "text",
            Kind::Subpixel,
            384,
            &[(7, 11), (12, 16), (8, 13), (16, 20)][..],
        ),
        ("emoji", Kind::Polychrome, 64, &[(32, 32)]),
        ("one-svg", Kind::Monochrome, 1, &[(256, 256)]),
        (
            "cross-row-128",
            Kind::Polychrome,
            2,
            &[(512, 128), (512, 16)],
        ),
        ("overflow", Kind::Monochrome, 5, &[(256, 256)]),
        ("mask", Kind::Monochrome, 100, &[(64, 64)]),
        ("large-mask", Kind::Monochrome, 9, &[(256, 256)]),
        (
            "boundary",
            Kind::Polychrome,
            4,
            &[(16, 16), (512, 128), (512, 256), (512, 512)],
        ),
        (
            "mixed",
            Kind::Polychrome,
            384,
            &[(28, 24), (72, 56), (16, 15), (32, 48)],
        ),
        ("full", Kind::Subpixel, 4096, &[(16, 16)]),
        ("multi", Kind::Polychrome, 3072, &[(32, 32)]),
        ("dedicated", Kind::Polychrome, 4, &[(513, 32), (32, 513)]),
    ] {
        let glyphs: Vec<_> = (0..count)
            .map(|i| Glyph::new(kind, i, shapes[i % shapes.len()]))
            .collect();
        let cols = count.min(64);
        let dimensions = size(
            DevicePixels(4 * cols as i32),
            DevicePixels(4 * count.div_ceil(cols) as i32),
        );
        let mut tiles = Vec::with_capacity(count);
        for mode in ["cold", "refill"] {
            let keep = usize::from(mode == "refill");
            for round in 0..rounds + 3 {
                for glyph in glyphs[keep..].iter().rev() {
                    atlas.remove(&glyph.key);
                }
                renderer.render_scene_to_image(&empty, dimensions)?;
                let mut misses = 0;
                tiles.clear();
                let start = Instant::now();
                let before = cycles();
                for glyph in &glyphs {
                    tiles.push(glyph.insert(&*atlas, &mut misses)?);
                }
                let elapsed = cycles() - before;
                let upload = start.elapsed().as_nanos();
                renderer.render_scene_to_image(&empty, dimensions)?;
                let drained = start.elapsed().as_nanos();
                assert_eq!(misses, count - keep);
                let mut pages = HashSet::new();
                for (tile, glyph) in tiles.iter().zip(&glyphs) {
                    assert_eq!(*tile, glyph.insert(&*atlas, &mut misses)?);
                    assert_eq!(tile.bounds.size, glyph.dimensions);
                    pages.insert(tile.texture_id);
                }
                assert_eq!(misses, count - keep);
                let bytes: usize = pages.iter().map(|&id| atlas.texture_bytes(id)).sum();
                let image = renderer.render_scene_to_image(&scene_for(&tiles, cols), dimensions)?;
                for (j, pixel) in image.pixels().iter().enumerate() {
                    let width = dimensions.width.0 as usize;
                    let i = (j / width / 4) * cols + (j % width / 4);
                    if i < count {
                        assert_eq!(
                            *pixel, glyphs[i].expected,
                            "{name}/{mode}/{round}: tile {i}"
                        );
                    }
                }
                if round >= 3 {
                    println!(
                        "{name},{mode},{},{count},{},{bytes},{misses},{elapsed},{upload},{drained}",
                        round - 2,
                        pages.len()
                    );
                }
            }
        }
        for glyph in &glyphs {
            atlas.remove(&glyph.key);
        }
        assert!(
            tiles
                .iter()
                .all(|tile| atlas.texture_bytes(tile.texture_id) == 0)
        );
    }
    Ok(())
}
