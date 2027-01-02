// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::details::tests::{chamber_window, draw, trial};
use gpui::TestAppContext;

#[test]
fn sidebar_navigation_releases_the_preview_and_restores_the_same_pose() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), Some(0))?;
    draw(&mut window);
    let (orbit, layout, image) = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        panel.update(cx, |view, cx| {
            view.orbit.zoom = 1.5;
            let layout = Arc::downgrade(view.layout.as_ref().unwrap());
            let image = view.frame.as_ref().unwrap().image.clone();
            view.suspend(cx);
            assert!(view.layout.is_none() && view.frame.is_none());
            assert!(view.loading.is_none() && view.rendering.is_none());
            (view.orbit, layout, image)
        })
    });
    window.run_until_parked();
    assert!(layout.upgrade().is_none());
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(!window.has_image_atlas_entry(&image));
        panel.update(cx, |view, cx| view.loaded(Ok(trial()), cx));
    });
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert!(view.layout.is_some());
        assert!(
            view.frame
                .as_ref()
                .is_some_and(|frame| frame.orbit == orbit)
        );
        assert_eq!(view.orbit.focus, Some(0));
    });
    app.quit();
    Ok(())
}
