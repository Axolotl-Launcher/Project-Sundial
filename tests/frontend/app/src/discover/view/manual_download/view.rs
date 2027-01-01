// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Palette, WindowOptions, kit, size};
use gpui::{TestAppContext, VisualTestContext};

struct PendingDownload;

impl Render for PendingDownload {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_4()
            .child(choice_placeholder(cx))
            .child(dependency_placeholder(cx))
    }
}

#[test]
fn loading_fields_fit_side_by_side_above_the_dependency_rows() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| PendingDownload)
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    for width in [320., 540.] {
        test.simulate_resize(size(px(width), px(420.)));
        test.update(|window, cx| {
            window.draw(cx).clear(cx);
            let mut fields: Vec<_> = window
                .painted_quads()
                .into_iter()
                .map(|quad| quad.bounds.map(|v| px(v.as_f32() / window.scale_factor())))
                .filter(|rect| rect.size.height == px(44.))
                .collect();
            fields.dedup();
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].size, fields[1].size);
            assert!(fields[0].right() < fields[1].left() && fields[1].right() <= px(width));
        });
        let choices = test.debug_bounds("download-choices-loading").unwrap();
        let dependencies = test.debug_bounds("download-dependencies-loading").unwrap();
        assert!(dependencies.top() > choices.bottom());
        assert!(dependencies.size.height >= px(88.));
    }
    app.quit();
    Ok(())
}
