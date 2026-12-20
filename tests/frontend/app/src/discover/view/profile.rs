// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::game_ranges;

#[cfg(debug_assertions)]
mod compatibility_list {
    use axlauncher_ui::prelude::*;
    use axlauncher_ui::{ElementId, div, px};
    use gpui::VisualTestContext;

    pub(super) struct Preview(pub &'static str, pub usize);

    impl gpui::Render for Preview {
        fn render(
            &mut self,
            w: &mut gpui::Window,
            cx: &mut gpui::Context<'_, Self>,
        ) -> impl gpui::IntoElement {
            let profile = super::super::ProjectProfile {
                games: (1..=self.1).map(|n| format!("26.4-snapshot-{n}")).collect(),
                client: true,
                ..Default::default()
            };
            div().w(px(304.)).children(super::super::compatibility(
                &profile,
                ElementId::from(self.0),
                w,
                cx,
            ))
        }
    }

    pub(super) fn height(window: &mut VisualTestContext) -> f32 {
        window.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.painted_quads()
                .iter()
                .filter(|q| q.bounds.size.width.as_f32() == 304. * w.scale_factor())
                .map(|q| q.bounds.size.height.as_f32() / w.scale_factor())
                .fold(0., f32::max)
        })
    }

    pub(super) fn tail_height(window: &mut VisualTestContext) -> f32 {
        window
            .debug_bounds("project-games-tail")
            .expect("expanded labels container")
            .size
            .height
            .as_f32()
    }
}

#[cfg(debug_assertions)]
#[test]
fn long_compatibility_lists_expand_and_collapse_per_project() -> gpui::Result<()> {
    use axlauncher_ui::prelude::*;
    use axlauncher_ui::{Palette, WindowOptions, kit};
    use compatibility_list::{Preview, height, tail_height};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use std::time::Duration;

    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Preview("first", 48))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let clock = app.executor();
    let compact = height(&mut window);
    assert!(compact > 0. && compact < 400.);
    assert!(window.debug_bounds("project-games-more-43").is_some());
    let toggle = window.debug_bounds("project-games").unwrap();
    window.simulate_click(toggle.center(), Modifiers::default());
    clock.advance_clock(Duration::from_millis(70));
    height(&mut window);
    let opening = tail_height(&mut window);
    assert!(opening > 0.);
    assert!(window.debug_bounds("project-games-more-43").is_some());
    clock.advance_clock(Duration::from_millis(300));
    height(&mut window);
    let expanded_tail = tail_height(&mut window);
    let expanded = height(&mut window);
    assert!(expanded > compact * 2.);
    assert!(expanded_tail > opening);
    let collapse = window.debug_bounds("project-games").unwrap();
    window.simulate_click(collapse.center(), Modifiers::default());
    clock.advance_clock(Duration::from_millis(70));
    height(&mut window);
    let closing_tail = tail_height(&mut window);
    assert!(closing_tail > 0. && closing_tail < expanded_tail);
    clock.advance_clock(Duration::from_millis(300));
    assert!((height(&mut window) - compact).abs() <= 3.);
    window.simulate_click(toggle.center(), Modifiers::default());
    clock.advance_clock(Duration::from_millis(300));
    assert!(height(&mut window) > compact);
    let switch = |window: &mut VisualTestContext, project, count| {
        view.update(window, |preview, cx| {
            *preview = Preview(project, count);
            cx.notify();
        });
    };
    switch(&mut window, "second", 48);
    assert_eq!(height(&mut window), compact);
    switch(&mut window, "six", 6);
    assert!(window.debug_bounds("project-games-more-1").is_some());
    assert!(window.debug_bounds("project-games").is_some());

    switch(&mut window, "five", 5);
    assert!(window.debug_bounds("project-games").is_none());
    app.quit();
    Ok(())
}

#[test]
fn compatibility_combines_only_consecutive_patches_in_the_same_series() {
    let versions = [
        "26.2", "26.1.2", "26.1.1", "26.1", "1.21.5", "1.21.3", "1.21.2",
    ];
    assert_eq!(
        game_ranges(&versions.map(String::from)),
        ["26.2", "26.1–26.1.2", "1.21.5", "1.21.2–1.21.3"]
    );
    assert_eq!(game_ranges(&["26.4-rc-2".into()]), ["26.4-rc-2"]);
}

#[test]
fn snapshots_and_previews_keep_their_place_among_release_ranges() {
    let versions = [
        "26.4-rc-2",
        "26.3.2",
        "26.3.1",
        "25w14a",
        "1.21.1",
        "1.21",
        "beta.1.2",
        "beta.1.1",
    ];
    assert_eq!(
        game_ranges(&versions.map(String::from)),
        [
            "26.4-rc-2",
            "26.3.1–26.3.2",
            "25w14a",
            "1.21–1.21.1",
            "beta.1.2",
            "beta.1.1"
        ]
    );
}
