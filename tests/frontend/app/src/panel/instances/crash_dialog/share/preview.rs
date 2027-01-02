// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Palette, WindowOptions, accessibility_snapshots, kit};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn closing_a_pending_preview_releases_it_and_leaves_the_next_dialog_alone() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| super::super::tests::Content)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let ownership = window.update(|window, cx| {
        let state = Rc::new(RefCell::new(Stage::Preparing));
        let ownership = Rc::downgrade(&state);
        confirm(&state, window, cx);
        assert!(matches!(*state.borrow(), Stage::Preparing));
        show(state, window, cx);
        window.draw(cx).clear(cx);
        assert!(window.has_active_dialog(cx));
        assert!(
            !accessibility_snapshots(window)
                .iter()
                .any(|node| node.label() == Some(tr(cx, "crash.upload-confirm")))
        );
        ownership
    });
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    window.update(|w, cx| assert!(w.has_active_dialog(cx)));
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    window.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Another dialog"));
        window.draw(cx).clear(cx);
        assert!(ownership.upgrade().is_none());
        assert!(window.has_active_dialog(cx));
    });
    app.quit();
    Ok(())
}
