// Local capture fixture. To run, put in crates/gpui/tests/list_anchor_preview.rs
// and test with --features test-support,gpui_platform/test-support.
use gpui::{
    AnyWindowHandle, FollowMode, HeadlessAppContext, InputEvent, ListAlignment, ListOffset,
    ListState, ScrollDelta, ScrollEvent, Window, div, list, point, prelude::*, px, rgb, size,
};
use std::sync::Arc;

struct History(ListState);
impl Render for History {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let base = 18 - self.0.item_count();
        list(self.0.clone(), move |index, _, _| {
            let row = index + base;
            let (height, bg) = match row {
                8 => (120., 0xe0e7f2),
                9 => (30., 0xede3ff),
                10 => (40., 0xadeacb),
                _ => (40., if row % 2 == 0 { 0xe8eef7 } else { 0xf7f9fc }),
            };
            div()
                .bg(rgb(bg))
                .text_color(rgb(0x19253b))
                .flex()
                .flex_col()
                .justify_between()
                .font_family("IBM Plex Sans")
                .text_size(px(13.))
                .line_height(px(16.))
                .px(px(10.))
                .py(px(2.))
                .w_full()
                .h(px(height))
                .child(format!("Message {row}   /   {height} px"))
                .when(row == 8, |el| {
                    el.child("Message 8   /   continued")
                        .child("Message 8   /   end")
                })
                .into_any_element()
        })
        .size_full()
    }
}

#[test]
fn draw_history() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let bytes = include_bytes!("../../../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf");
    cx.text_system()
        .add_fonts(vec![std::borrow::Cow::Borrowed(bytes.as_slice())])
        .unwrap();
    let state = ListState::new(8, ListAlignment::Bottom, px(0.)).with_uniform_item_height(px(20.));
    state.set_follow_mode(FollowMode::Tail);
    let window: AnyWindowHandle = cx
        .open_window(size(px(235.), px(100.)), |_, cx| {
            cx.new(|_| History(state.clone()))
        })
        .unwrap()
        .into();
    cx.simulate_window_scale_factor_change(window, 2.);
    let draw = |cx: &mut HeadlessAppContext| {
        cx.update_window(window, |_, window, app| {
            window.refresh();
            window.draw(app).clear(app);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let save = |cx: &mut HeadlessAppContext, name| {
        let image = cx.capture_screenshot(window).unwrap();
        let size = image.size();
        let image = image::RgbaImage::from_raw_bgra(
            size.width.into(),
            size.height.into(),
            image.into_bytes(),
        )
        .unwrap();
        image
            .save(format!("../../target/history-{name}.png"))
            .unwrap();
        println!(
            "{name}: {:?}, row 10: {:?}",
            state.logical_scroll_top(),
            state.bounds_for_item(10)
        );
    };
    draw(&mut cx);
    state.scroll_to(ListOffset {
        item_ix: 0,
        offset_in_item: px(5.),
    });
    draw(&mut cx);
    state.splice(0..0, 10);
    draw(&mut cx);
    save(&mut cx, "start");
    let wheel = |delta| {
        ScrollEvent {
            position: point(px(1.), px(1.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
            ..Default::default()
        }.to_platform_input()
    };
    cx.update_window(window, |_, window, app| {
        window.dispatch_event(wheel(15.), app);
        state.scroll_by(px(-80.));
        window.dispatch_event(wheel(-10.), app);
        println!("before layout: {:?}", state.logical_scroll_top());
    }).unwrap();
    draw(&mut cx);
    save(
        &mut cx,
        if state.logical_scroll_top().item_ix == 8 {
            "after"
        } else {
            "before"
        },
    );
    assert_eq!(
        state.logical_scroll_top(),
        ListOffset {
            item_ix: 8,
            offset_in_item: px(70.)
        }
    );
}
