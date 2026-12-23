#[gpui::test]
fn cached_ancestor_clip_toggle_matches_full_paint(cx: &mut TestAppContext) {
    let mut checks = 0;
    for scale in [1., 1.25, 1.5, 2.] {
        for axis in 0..3 {
            for nested in [false, true] {
                let window = cx.add_empty_window();
                window.simulate_mouse_move(
                    point(px(133.), px(121.)),
                    None,
                    crate::Modifiers::none(),
                );
                window.update(|window, cx| {
                    window.set_scale_factor(scale);
                    window.replace_root(cx, |_, cx| {
                        let label = fn_view(cx, |_, _| {
                            div()
                                .size(px(72.))
                                .bg(crate::blue())
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(43.))
                                        .left(px(43.))
                                        .size(px(15.))
                                        .bg(crate::red()),
                                )
                                .into_any_element()
                        });
                        let inner = if nested {
                            fn_view(cx, move |_, _| {
                                div()
                                    .size_full()
                                    .child(cached_box(&label, 72.))
                                    .into_any_element()
                            })
                        } else {
                            label
                        };
                        FnView(Box::new(move |_, _| {
                            div()
                                .ml(px(5.7))
                                .mt(px(2.25))
                                .size(px(26.25))
                                .hover(move |style| match axis {
                                    0 => style.overflow_x_hidden(),
                                    1 => style.overflow_y_hidden(),
                                    _ => style.overflow_hidden(),
                                })
                                .child(cached_box(&inner, 72.))
                                .into_any_element()
                        }))
                    });
                });
                for inside in [false, true, true, false, true, false] {
                    let p = if inside {
                        point(px(13.), px(15.))
                    } else {
                        point(px(115.), px(100.))
                    };
                    window.simulate_mouse_move(p, None, crate::Modifiers::none());
                    for _ in 0..3 {
                        if window.update(|w, cx| w.simulate_next_frame(cx)) == 0 {
                            break;
                        }
                    }
                    let replay = window.update(|w, cx| {
                        assert_eq!(w.simulate_next_frame(cx), 0);
                        w.painted_quads()
                    });
                    let fresh = window.update(|w, cx| {
                        w.refresh();
                        w.draw(cx).clear(cx);
                        w.painted_quads()
                    });
                    assert!(!fresh.is_empty());
                    let mask = fresh[0].content_mask.bounds.size;
                    if axis != 1 {
                        assert_eq!(mask.width.0 < 40. * scale, inside);
                    }
                    if axis != 0 {
                        assert_eq!(mask.height.0 < 40. * scale, inside);
                    }
                    assert_eq!(
                        replay, fresh,
                        "axis={axis}, nested={nested}, scale={scale}, inside={inside}"
                    );
                    checks += 1;
                }
            }
        }
    }
    println!("{checks} cached clip transitions matched a fresh draw");
}
