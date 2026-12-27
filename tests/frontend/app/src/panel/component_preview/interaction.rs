// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{WindowExt, point, px};
use gpui::{Modifiers, TestAppContext};

use super::super::test_support::{focus_first, press_key};
use super::super::tests::{Surface, interaction_fixture};

#[test]
fn confirmation_requires_an_explicit_button_and_returns_focus() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let mut window = interaction_fixture(&app, Surface::Destructive)?;
    let trigger = focus_first(&mut window);

    press_key(&mut window, "enter");
    window.update(|window, cx| assert!(window.has_active_dialog(cx)));
    // The destructive alert focuses Cancel first, so bare Enter cancels rather than confirms.
    press_key(&mut window, "enter");
    window.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(trigger.is_focused(window));
    });

    press_key(&mut window, "enter");
    window.update(|window, cx| assert!(window.has_active_dialog(cx)));
    press_key(&mut window, "escape");
    window.update(|window, cx| {
        assert!(window.has_active_dialog(cx), "Escape must not dismiss");
    });
    window.simulate_click(point(px(8.), px(100.)), Modifiers::default());
    window.update(|window, cx| {
        assert!(
            window.has_active_dialog(cx),
            "The backdrop must not dismiss"
        );
    });

    press_key(&mut window, "tab");
    press_key(&mut window, "shift-tab");
    press_key(&mut window, "enter");
    window.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(trigger.is_focused(window));
    });
    app.quit();
    Ok(())
}
