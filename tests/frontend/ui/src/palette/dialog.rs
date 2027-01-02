// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

struct DialogHost;

impl kit::Render for DialogHost {
    fn render(
        &mut self,
        window: &mut kit::Window,
        cx: &mut kit::Context<'_, Self>,
    ) -> impl kit::IntoElement {
        use kit::{ParentElement, Styled};
        kit::div()
            .size_full()
            .children(crate::dialog_smoke(window, cx))
    }
}

#[test]
fn dialog_smoke_fades_in_and_reverses_on_dismissal() -> kit::Result<()> {
    use crate::{AppContext, WindowExt};
    use std::time::Duration;
    let app = kit::TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(crate::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| DialogHost)
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.update(|window, cx| {
        crate::open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Smoke"));
    });
    window.run_until_parked();
    smoke_alpha(&mut window);
    let clock = app.executor();
    clock.advance_clock(Duration::from_millis(60));
    let entering = smoke_alpha(&mut window);
    assert!(
        entering > 0. && entering < 0.55,
        "Smoke alpha at 60ms: {entering}"
    );
    clock.advance_clock(Duration::from_millis(180));
    let rest = smoke_alpha(&mut window);
    assert!((rest - 140. / 255.).abs() < 0.01);
    window.update(|window, cx| window.close_dialog(cx));
    smoke_alpha(&mut window);
    clock.advance_clock(Duration::from_millis(60));
    let leaving = smoke_alpha(&mut window);
    assert!(leaving > 0. && leaving < rest);
    window.update(|window, cx| {
        crate::open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Reopen"));
    });
    assert!((smoke_alpha(&mut window) - leaving).abs() < 0.01);
    clock.advance_clock(Duration::from_millis(60));
    assert!(smoke_alpha(&mut window) > leaving);
    window.update(|window, cx| window.close_dialog(cx));
    smoke_alpha(&mut window);
    clock.advance_clock(Duration::from_millis(220));
    assert_eq!(smoke_alpha(&mut window), 0.);
    app.quit();
    Ok(())
}

fn smoke_alpha(window: &mut kit::VisualTestContext) -> f32 {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let size = window.viewport_size().scale(window.scale_factor());
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds.size == size)
            .filter_map(|quad| quad.background.as_solid())
            .filter(|fill| fill.l == 0. && fill.a < 1.)
            .map(|fill| fill.a)
            .fold(0., f32::max)
    })
}
