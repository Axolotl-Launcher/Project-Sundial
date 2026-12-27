// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{AppContext, Context, Palette, Render, WindowOptions, kit};

struct PreviewBody(usize);

impl Render for PreviewBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let content = div().size(px(48.)).bg(cx.theme().foreground);
        div()
            .pt(px(80.))
            .child(slide_preview(content, self.0, window, cx))
    }
}

fn sample(window: &mut kit::VisualTestContext) -> (Pixels, f32) {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .find_map(|quad| {
                let bounds = quad.bounds.map(|value| px(value.as_f32() / scale));
                (bounds.size.width == px(48.))
                    .then_some((bounds.top(), quad.background.as_solid()?.a))
            })
            .expect("visible preview body")
    })
}

#[test]
fn preview_navigation_follows_the_arrow_and_settles_without_linear_motion() -> kit::Result<()> {
    let app = kit::TestAppContext::single();
    let (handle, view) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| PreviewBody(3))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    let rest = sample(&mut window);
    let clock = app.executor();
    for (index, direction) in [(4, 1.), (3, -1.)] {
        view.update(&mut window, |view, cx| {
            view.0 = index;
            cx.notify();
        });
        window.update(|window, cx| window.draw(cx).clear(cx));
        clock.advance_clock(ENTER_DURATION / 4);
        let (top, alpha) = sample(&mut window);
        assert!((top - rest.0) * direction > Pixels::ZERO);
        assert!(alpha > 0. && alpha < 1.);
        clock.advance_clock(ENTER_DURATION / 4);
        let (halfway, alpha) = sample(&mut window);
        let remaining = (halfway - rest.0) * direction;
        assert!(remaining > Pixels::ZERO && remaining < PREVIEW_TRAVEL / 2.);
        assert_eq!(alpha, 1.);
        clock.advance_clock(ENTER_DURATION / 2);
        assert_eq!(sample(&mut window), rest);
    }
    app.update(|cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |view, cx| {
            view.0 = 4;
            cx.notify();
        });
    });
    assert_eq!(sample(&mut window), rest);
    app.quit();
    Ok(())
}
