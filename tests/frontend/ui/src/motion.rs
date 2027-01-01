// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::mode::{
    animation_enabled, expensive_effects_enabled, install_mode_runtime, long_timers_enabled,
    mode_capabilities, mode_forces_reduced_motion, motion_preference, reduced_motion, set_mode,
    set_motion_preference,
};
use crate::{AppContext, Context, Palette, Render, WindowOptions, kit};
use axlauncher_mode::{Mode, ModeSource, MotionPreference};

struct PreviewBody(usize);

struct Artwork(bool);

impl Render for Artwork {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let alpha = image_reveal("card-art", self.0, window, cx);
        div().child(div().size(px(48.)).bg(cx.theme().foreground).opacity(alpha))
    }
}

fn artwork_frame(mode: Mode, elapsed: Duration) -> kit::Result<f32> {
    let app = kit::TestAppContext::single();
    let (handle, view) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        install_mode_runtime(cx, ModeSource::new(mode), MotionPreference::Standard);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Artwork(false))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|w, cx| w.draw(cx).clear(cx));
    view.update(&mut window, |art, cx| {
        art.0 = true;
        cx.notify();
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.executor().advance_clock(elapsed);
    let alpha = sample(&mut window).1;
    app.quit();
    Ok(alpha)
}

#[test]
fn balanced_artwork_fades_in_then_settles() -> kit::Result<()> {
    let middle = artwork_frame(Mode::Balanced, Duration::from_millis(90))?;
    assert!(middle > 0. && middle < 1.);
    assert!(artwork_frame(Mode::Balanced, Duration::from_millis(200))? > 0.999);
    Ok(())
}

#[test]
fn performance_artwork_does_not_wait_for_a_fade() -> kit::Result<()> {
    assert!(artwork_frame(Mode::Performance, Duration::from_millis(1))? > 0.999);
    Ok(())
}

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

#[test]
fn motion_mode_linkage_forces_reduced_and_restores_preference() {
    let app = kit::TestAppContext::single();
    let source = ModeSource::new(Mode::Balanced);
    let api = source.api();
    app.update(|cx| {
        cx.set_reduce_motion(true);
        install_mode_runtime(cx, source.clone(), MotionPreference::System);
    });
    app.read(|cx| {
        assert_eq!(motion_preference(cx), MotionPreference::System);
        assert!(reduced_motion(cx));
        assert!(!animation_enabled(cx));
        assert!(!mode_forces_reduced_motion(cx));
        assert!(
            mode_capabilities(cx).is_some_and(|capabilities| capabilities.allows_full_motion())
        );
    });

    app.update(|cx| set_motion_preference(cx, MotionPreference::Standard));
    app.read(|cx| {
        assert!(!reduced_motion(cx));
        assert!(animation_enabled(cx));
        assert!(long_timers_enabled(cx));
        assert!(expensive_effects_enabled(cx));
    });

    app.update(|cx| assert!(set_mode(cx, Mode::Performance)));
    app.read(|cx| {
        assert_eq!(motion_preference(cx), MotionPreference::Standard);
        assert!(mode_forces_reduced_motion(cx));
        assert!(reduced_motion(cx));
        assert!(!animation_enabled(cx));
        assert!(!long_timers_enabled(cx));
        assert!(!expensive_effects_enabled(cx));
        assert!(mode_capabilities(cx).is_some_and(|capabilities| capabilities.simplified_ui()));
    });

    app.update(|cx| assert!(set_mode(cx, Mode::Balanced)));
    app.read(|cx| {
        assert!(!reduced_motion(cx));
        assert!(animation_enabled(cx));
        assert!(long_timers_enabled(cx));
        assert!(expensive_effects_enabled(cx));
    });

    app.update(|cx| set_motion_preference(cx, MotionPreference::Reduced));
    app.read(|cx| {
        assert!(reduced_motion(cx));
        assert!(!animation_enabled(cx));
        assert!(!long_timers_enabled(cx));
        assert!(!expensive_effects_enabled(cx));
    });

    app.update(|cx| set_motion_preference(cx, MotionPreference::System));
    app.read(|cx| {
        assert!(reduced_motion(cx));
        assert!(api.capabilities().allows_full_motion());
    });
    app.update(|cx| cx.set_reduce_motion(false));
    app.read(|cx| assert!(!reduced_motion(cx)));
    app.update(|cx| {
        assert!(set_mode(cx, Mode::Performance));
        assert!(set_mode(cx, Mode::Balanced));
    });
    app.read(|cx| assert!(!reduced_motion(cx)));
}

#[test]
fn balanced_standard_animates_feedback_and_performance_skips_it() -> kit::Result<()> {
    let app = kit::TestAppContext::single();
    let source = ModeSource::new(Mode::Balanced);
    let (handle, view) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        install_mode_runtime(cx, source.clone(), MotionPreference::Standard);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| PreviewBody(3))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    assert!(!app.read(reduced_motion));
    assert!(app.read(animation_enabled));
    assert!(app.read(long_timers_enabled));
    assert!(app.read(expensive_effects_enabled));
    let rest = sample(&mut window);
    let clock = app.executor();

    view.update(&mut window, |view, cx| {
        view.0 = 4;
        cx.notify();
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(ENTER_DURATION / 4);
    let (top, alpha) = sample(&mut window);
    assert!(top - rest.0 > Pixels::ZERO);
    assert!(alpha > 0. && alpha < 1.);
    clock.advance_clock(ENTER_DURATION / 2);
    assert!(alpha > 0. && alpha < 1.);
    clock.advance_clock(ENTER_DURATION);
    assert_eq!(sample(&mut window), rest);

    app.update(|cx| {
        assert!(set_mode(cx, Mode::Performance));
        assert!(reduced_motion(cx));
        assert!(!animation_enabled(cx));
        assert!(!long_timers_enabled(cx));
        assert!(!expensive_effects_enabled(cx));
    });
    view.update(&mut window, |view, cx| {
        view.0 = 3;
        cx.notify();
    });
    assert_eq!(sample(&mut window), rest);

    app.update(|cx| {
        assert!(set_mode(cx, Mode::Balanced));
        set_motion_preference(cx, MotionPreference::Reduced);
    });
    app.read(|cx| {
        assert!(reduced_motion(cx));
        assert!(!animation_enabled(cx));
        assert!(!long_timers_enabled(cx));
        assert!(!expensive_effects_enabled(cx));
    });
    view.update(&mut window, |view, cx| {
        view.0 = 4;
        cx.notify();
    });
    assert_eq!(sample(&mut window), rest);
    app.quit();
    Ok(())
}
