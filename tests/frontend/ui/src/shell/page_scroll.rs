// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    AppContext, Context, Palette, Render, ScrollEvent, WindowOptions, div, kit, point, px,
};

struct Page(ScrollHandle);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let body = v_flex().child(div().h(px(3000.)).flex_shrink_0());
        v_flex()
            .size(px(300.))
            .child(page_scroll("test-page", body).track_scroll(&self.0))
    }
}

#[test]
fn wheel_eases_accumulates_and_yields_to_direct_input() -> kit::Result<()> {
    let app = kit::TestAppContext::single();
    let scroll = ScrollHandle::new();
    let page_scroll = scroll.clone();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|_| Page(page_scroll.clone()))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    let clock = app.executor();
    let draw = |window: &mut kit::VisualTestContext, elapsed| {
        clock.advance_clock(elapsed);
        window.update(|window, cx| window.draw(cx).clear(cx));
        scroll.offset().y
    };
    let wheel = |window: &mut kit::VisualTestContext, delta| {
        window.simulate_event(ScrollEvent {
            position: point(px(50.), px(50.)),
            delta,
            ..Default::default()
        });
    };
    assert_eq!(draw(&mut window, Duration::ZERO), px(0.));
    let down = ScrollDelta::Lines(point(0., -3.));
    let step = window.update(|w, _| down.pixel_delta(w.line_height()).y);
    wheel(&mut window, down);
    let midway = draw(&mut window, WHEEL_DURATION / 2);
    assert!(midway > step && midway < step / 2., "{midway:?} {step:?}");
    wheel(&mut window, down);
    assert_eq!(draw(&mut window, WHEEL_DURATION), step * 2.);
    wheel(&mut window, down);
    let before = draw(&mut window, WHEEL_DURATION / 4);
    wheel(&mut window, ScrollDelta::Lines(point(0., 3.)));
    assert!(draw(&mut window, WHEEL_DURATION / 4) > before);
    let direct = scroll.offset().y - px(7.);
    wheel(&mut window, ScrollDelta::Pixels(point(px(0.), px(-7.))));
    assert_eq!(draw(&mut window, WHEEL_DURATION), direct);
    wheel(&mut window, down);
    draw(&mut window, WHEEL_DURATION / 4);
    scroll.set_offset(point(px(0.), px(0.)));
    assert_eq!(draw(&mut window, WHEEL_DURATION), px(0.));
    app.update(|cx| cx.set_reduce_motion(true));
    wheel(&mut window, down);
    assert_eq!(draw(&mut window, Duration::ZERO), step);
    app.quit();
    Ok(())
}
