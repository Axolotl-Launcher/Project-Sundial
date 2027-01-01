// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn labeled_buttons_use_the_ardot_metrics_for_each_size() {
    for (size, text, line, icon, gap) in [
        (Size::XSmall, 12., 16., 12., 4.),
        (Size::Small, 13., 18., 14., 6.),
        (Size::Medium, 14., 20., 16., 6.),
        (Size::Large, 18., 24., 20., 10.),
    ] {
        let metrics = Metrics::for_size(size);
        assert_eq!(
            (metrics.text, metrics.line, metrics.icon, metrics.gap),
            (px(text), px(line), px(icon), px(gap))
        );
    }
}

#[cfg(feature = "test-support")]
mod interaction {
    use crate::{
        AppContext, Context, Disableable, InteractiveElement, IntoElement, Modifiers, MouseButton,
        Palette, ParentElement, Render, Styled, Window, WindowOptions, kit, primary_button, px,
        rgb, v_flex,
    };

    struct Actions;

    impl Render for Actions {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            v_flex()
                .p_5()
                .gap_3()
                .items_start()
                .children([false, true].map(|disabled| {
                    let id = if disabled { "disabled" } else { "enabled" };
                    primary_button(id, false, cx)
                        .debug_selector(move || id.into())
                        .disabled(disabled)
                        .label("Install")
                }))
        }
    }

    #[test]
    fn primary_pill_paints_pointer_states_and_stays_neutral_when_disabled() -> kit::Result<()> {
        let app = kit::TestAppContext::single();
        let (handle, _) = crate::test_window!(&app, |cx| {
            Palette::Light.install(cx);
            kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Actions))
        })?;
        let mut window = kit::VisualTestContext::from_window(handle, &app);
        window.update(|w, cx| w.draw(cx).clear(cx));
        let enabled = window.debug_bounds("enabled").unwrap();
        let disabled = window.debug_bounds("disabled").unwrap();
        let check = |window: &mut kit::VisualTestContext, expected| {
            window.update(|w, cx| {
                w.draw(cx).clear(cx);
                for (bounds, fill) in [(enabled, expected), (disabled, 0xF0F3F6)] {
                    let quad = w
                        .painted_quads()
                        .into_iter()
                        .filter(|q| {
                            q.bounds == bounds.scale(w.scale_factor())
                                && q.background.as_solid() == Some(rgb(fill).into())
                        })
                        .max_by_key(|q| q.corner_radii.top_left.as_f32() as i32)
                        .expect("action background");
                    assert_eq!(quad.corner_radii.top_left, px(20.).scale(w.scale_factor()));
                }
            });
        };
        assert_eq!(enabled.size.height, px(40.));
        check(&mut window, 0xDA2576);
        let mouse = Modifiers::default();
        window.simulate_mouse_move(enabled.center(), None, mouse);
        check(&mut window, 0xC9226D);
        window.simulate_mouse_down(enabled.center(), MouseButton::Left, mouse);
        check(&mut window, 0xB71F63);
        window.simulate_mouse_up(enabled.center(), MouseButton::Left, mouse);
        window.simulate_mouse_move(disabled.center(), None, mouse);
        check(&mut window, 0xDA2576);
        app.quit();
        Ok(())
    }
}
