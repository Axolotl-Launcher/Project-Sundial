// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DesktopLifecycle, Page, click, library_window, px, size, tr, wait_for, wait_until};
use axlauncher_ui::WindowExt;
use gpui::{Modifiers, Role, VisualTestContext};

#[test]
fn deleting_from_settings_dismisses_the_dialog_and_notifies_from_either_page() {
    for from_details in [false, true] {
        delete_from_settings(from_details);
    }
}

fn delete_from_settings(from_details: bool) {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(900.)));
    if from_details {
        click(&mut window, "tile-cover:Alpha");
        click(&mut window, "instance-detail-settings");
    } else {
        click(&mut window, "tile-more:Alpha");
        window.run_until_parked();
        let settings = window.update(|w, cx| {
            w.draw(cx).clear(cx);
            axlauncher_ui::accessibility_snapshots(w)
                .into_iter()
                .filter(|node| node.visible() && node.role() == Some(Role::MenuItem))
                .find(|node| node.label() == Some(tr(cx, "navigation.settings")))
                .unwrap()
                .bounds()
        });
        window.simulate_click(settings.center(), Modifiers::default());
    }
    click(&mut window, "instance-settings-delete");
    click_confirmation(&mut window, "quiet-confirmation-cancel");
    window.update(|w, cx| {
        assert!(w.notifications(cx).is_empty());
        assert_eq!(view.read(cx).page == Page::Instances, !from_details);
    });
    click(&mut window, "instance-settings-delete");
    click_confirmation(&mut window, "quiet-confirmation-action");
    // Observe delivery before drawing or sending any more input.
    wait_until(&mut window, "deletion toast", |window| {
        window.update(|w, cx| !w.notifications(cx).is_empty())
    });
    wait_for(&mut window, "tile-cover:Beta");
    window.update(|w, cx| assert_eq!(w.notifications(cx).len(), 1));
    assert_eq!(app.read(|cx| view.read(cx).page), Page::Instances);
    assert!(window.debug_bounds("tile-cover:Alpha").is_none());
    assert!(window.debug_bounds("instance-settings").is_none());
    assert!(window.debug_bounds("dialog-layer").is_none());
    app.quit();
}

fn click_confirmation(window: &mut VisualTestContext, name: &'static str) {
    window.run_until_parked();
    let center = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.path().last() == Some(&axlauncher_ui::ElementId::from(name)))
            .unwrap()
            .bounds()
            .center()
    });
    window.simulate_click(center, Modifiers::default());
}
