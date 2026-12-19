// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::game_ranges;

#[cfg(debug_assertions)]
#[test]
fn long_compatibility_lists_expand_and_collapse_per_project() -> gpui::Result<()> {
    use axlauncher_ui::prelude::*;
    use axlauncher_ui::{ElementId, Palette, WindowOptions, div, kit, px};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    struct Preview(&'static str);
    impl gpui::Render for Preview {
        fn render(
            &mut self,
            w: &mut gpui::Window,
            cx: &mut gpui::Context<'_, Self>,
        ) -> impl gpui::IntoElement {
            let profile = super::ProjectProfile {
                games: (1..=48).map(|n| format!("26.4-snapshot-{n}")).collect(),
                client: true,
                ..Default::default()
            };
            div().w(px(304.)).children(super::compatibility(
                &profile,
                ElementId::from(self.0),
                w,
                cx,
            ))
        }
    }
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Preview("first"))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let height = |window: &mut VisualTestContext| {
        window.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.painted_quads()
                .iter()
                .filter(|q| q.bounds.size.width.as_f32() == 304. * w.scale_factor())
                .map(|q| q.bounds.size.height.as_f32() / w.scale_factor())
                .fold(0., f32::max)
        })
    };
    let compact = height(&mut window);
    assert!(compact > 0. && compact < 400.);
    let toggle = window.debug_bounds("project-games").unwrap();
    window.simulate_click(toggle.center(), Modifiers::default());
    assert!(height(&mut window) > compact * 2.);
    let collapse = window.debug_bounds("project-games").unwrap();
    window.simulate_click(collapse.center(), Modifiers::default());
    assert_eq!(height(&mut window), compact);
    window.simulate_click(toggle.center(), Modifiers::default());
    assert!(height(&mut window) > compact);
    view.update(&mut window, |preview, cx| {
        preview.0 = "second";
        cx.notify();
    });
    assert_eq!(height(&mut window), compact);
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
