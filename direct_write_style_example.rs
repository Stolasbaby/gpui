use gpui::{
    HeadlessAppContext, HighlightStyle, StyledText, Window, div, prelude::*, px, rgb, size,
};
use std::sync::Arc;

struct Highlights;

impl Render for Highlights {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let line = |text: &'static str, matches: &[&str]| {
            let ranges = matches.iter().map(|s| {
                let start = text.find(s).unwrap();
                (
                    start..start + s.len(),
                    HighlightStyle {
                        color: Some(rgb(0x098078).into()),
                        ..Default::default()
                    },
                )
            });
            div().child(StyledText::new(text).with_highlights(ranges))
        };
        let emoji = "OK 👍🏽   👩‍💻   1️⃣   👨‍👩‍👧‍👦   ⭐️";
        let accents = "Cafe\u{301}    x\u{0301}    ب\u{064e}    कि    क्षि";
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .bg(rgb(0xf9fbfe))
            .text_color(rgb(0x1a2639))
            .font_family("Segoe UI")
            .child(div().text_size(px(15.)).child("Original"))
            .child(
                div()
                    .text_size(px(38.))
                    .child(line(emoji, &[]))
                    .child(line(accents, &[])),
            )
            .child(
                div()
                    .pt_2()
                    .text_size(px(15.))
                    .child("Color highlight ending inside each cluster"),
            )
            .child(
                div()
                    .text_size(px(38.))
                    .child(line(emoji, &["👍", "👩", "1", "👨", "⭐"]))
                    .child(line(accents, &["Cafe", "x", "ب", "क", "क्"])),
            )
    }
}

#[test]
fn style_example() -> anyhow::Result<()> {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let window = cx
        .open_window(size(px(720.), px(332.)), |_, cx| cx.new(|_| Highlights))?
        .into();
    for _ in 0..2 {
        cx.update_window(window, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        cx.run_until_parked();
    }
    let image = cx.capture_screenshot(window)?;
    eprintln!("{:?}", image.size());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/directwrite");
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("highlight.bgra"), image.into_bytes())?;
    Ok(())
}

#[test]
fn wrapped_devanagari() -> anyhow::Result<()> {
    use gpui::{SharedString, TextRun, TextSystem, WindowTextSystem, font};
    use std::borrow::Cow;
    let platform = gpui_platform::current_text_system();
    platform.add_fonts(vec![Cow::Borrowed(include_bytes!(
        "../../gpui_visual_tests/fonts/noto/NotoSansDevanagari-Regular.ttf"
    ))])?;
    let window = WindowTextSystem::new(Arc::new(TextSystem::new(platform)));
    let text: SharedString = "नि".repeat(20).into();
    let plain = TextRun {
        len: text.len(),
        font: font("Noto Sans Devanagari"),
        ..Default::default()
    };
    let runs = text
        .chars()
        .map(|ch| TextRun {
            len: ch.len_utf8(),
            color: if ch == 'न' {
                gpui::red()
            } else {
                gpui::black()
            },
            ..plain.clone()
        })
        .collect::<Vec<_>>();
    let w = window
        .shape_line(text.clone(), px(16.), std::slice::from_ref(&plain), None)
        .width
        / 20.
        * 10.5;
    let reference = window.shape_text(text.clone(), px(16.), &[plain], Some(w), None)?;
    let highlighted = window.shape_text(text, px(16.), &runs, Some(w), None)?;
    eprintln!(
        "width={w:?} reference rows={} text width={:?}, highlighted rows={} text width={:?}",
        reference[0].row_count(),
        reference[0].unwrapped_layout.width,
        highlighted[0].row_count(),
        highlighted[0].unwrapped_layout.width
    );
    assert_eq!(reference[0].row_count(), highlighted[0].row_count());
    Ok(())
}

#[test]
fn compare_clusters() -> anyhow::Result<()> {
    use gpui::{Font, FontFallbacks, FontRun, LineLayout, font};
    use std::borrow::Cow;
    let system = gpui_platform::current_text_system();
    system.add_fonts(vec![
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/lilex/Lilex-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../gpui_visual_tests/fonts/noto/NotoSansDevanagari-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../gpui_visual_tests/fonts/noto/NotoSansArabic-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../gpui_visual_tests/fonts/noto/NotoSansHebrew-Regular.ttf"
        )),
    ])?;
    let segoe = system.font_id(&font("Segoe UI"))?;
    let lilex = system.font_id(&font("Lilex"))?;
    let ibm = system.font_id(&font("IBM Plex Sans"))?;
    let fallback = system.font_id(&Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            "Noto Sans Devanagari".into(),
            "Noto Sans Arabic".into(),
            "Noto Sans Hebrew".into(),
            "Lilex".into(),
        ])),
        ..font("IBM Plex Sans")
    })?;
    let mut total = 0;
    let mut bad = 0;
    let mut wider = 0;
    let mut glyphs_changed = 0;
    let take = |layout: &LineLayout| {
        let glyphs = layout
            .runs
            .iter()
            .flat_map(|run| {
                run.glyphs
                    .iter()
                    .map(|g| (run.font_id, g.index, g.id, g.is_emoji, g.position))
            })
            .collect::<Vec<_>>();
        (
            layout.len,
            layout.width,
            layout.ascent,
            layout.descent,
            glyphs,
        )
    };
    for (prefix, suffix) in [
        ("Ж", "z"),
        ("א", "ב"),
        ("😀 ab", "👍!"),
        ("א 42", " abc"),
        ("hi\u{2028}xy", "\tword"),
        ("नमस्ते ", " >>"),
    ] {
        for base in [segoe, lilex, ibm, fallback] {
            let other = if base == lilex { ibm } else { lilex };
            for size in [12., 16., 23.375] {
                for cluster in [
                    "👩‍💻",
                    "👨‍👩‍👧‍👦",
                    "👍🏽",
                    "1️⃣",
                    "⭐️",
                    "★\u{fe0e}",
                    "e\u{301}",
                    "v\u{304}",
                    "e\u{301}\u{323}",
                    "ب\u{64e}",
                    "א\u{5b0}",
                    "नि",
                    "क्षि",
                    "🇬🇷",
                    "か\u{3099}",
                    "✌🏽",
                ] {
                    let text = format!("{prefix}{cluster}{suffix}>");
                    for mode in 0..3 {
                        let mut start = vec![];
                        if mode == 1 {
                            start.push(FontRun {
                                len: prefix.len(),
                                font_id: other,
                            });
                        }
                        let head = if mode == 1 { 0 } else { prefix.len() };
                        let run = |len| FontRun { len, font_id: base };
                        let mut end = vec![];
                        if mode == 2 {
                            end.push(FontRun {
                                len: 0,
                                font_id: other,
                            });
                        }
                        end.push(run(suffix.len()));
                        end.push(FontRun {
                            len: 1,
                            font_id: if mode == 1 { other } else { base },
                        });
                        let mut expected = start.clone();
                        expected.push(run(head + cluster.len()));
                        expected.extend_from_slice(&end);
                        let expected = take(&system.layout_line(&text, px(size), &expected));
                        assert!(expected.1 > px(0.));
                        for offset in cluster.char_indices().skip(1).map(|(i, _)| i).chain([0]) {
                            let mut split = start.clone();
                            let mut tail = end.clone();
                            if offset != 0 {
                                split.push(run(head + offset));
                                let i = usize::from(mode == 2);
                                tail[i].len += cluster.len() - offset;
                            } else {
                                for (i, ch) in cluster.char_indices() {
                                    split.push(run(ch.len_utf8() + if i == 0 { head } else { 0 }));
                                }
                            }
                            split.extend_from_slice(&tail);
                            let actual = take(&system.layout_line(&text, px(size), &split));
                            total += 1;
                            if actual != expected {
                                bad += 1;
                                wider += usize::from((actual.1 - expected.1).abs() > px(0.01));
                                glyphs_changed += usize::from(actual.4.len() != expected.4.len());
                                if bad <= 2 {
                                    eprintln!(
                                        "{text:?} {size} {base:?} {mode} split: {offset} {split:?} {expected:?} -> {actual:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "cluster comparison: {total} cases, {bad} different, {wider} width changes, {glyphs_changed} glyph count changes"
    );
    for (base, mark) in [(segoe, ibm), (ibm, segoe)] {
        let t = "x\u{301}";
        let split = system.layout_line(
            t,
            px(16.),
            &[
                FontRun {
                    len: 1,
                    font_id: base,
                },
                FontRun {
                    len: 2,
                    font_id: mark,
                },
            ],
        );
        assert_eq!(split.font_id_for_index(0), Some(base), "{split:?}");
        assert_eq!(split.font_id_for_index(1), Some(mark), "{split:?}");
    }
    assert_eq!(bad, 0);
    Ok(())
}
