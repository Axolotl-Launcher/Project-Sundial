// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DesktopLifecycle, Modifiers, Palette, VisualTestContext, click, library_window, px, size, tr,
    wait_for, wait_until,
};
use crate::{launches::Launch, panel::instances::crash_dialog::Attempt};
use axlauncher_core::desktop::{
    events::EventScope,
    launching::{LaunchFailureKind, LaunchOutcome},
};
use axlauncher_ui::{Role, WindowExt, accessibility_snapshots};

fn choose(window: &mut VisualTestContext, key: &'static str) {
    window.run_until_parked();
    let point = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .into_iter()
            .find(|n| n.visible() && n.label() == Some(tr(cx, key)))
            .unwrap_or_else(|| panic!("Missing action {key}"))
            .bounds()
            .center()
    });
    window.simulate_click(point, Modifiers::default());
    window.run_until_parked();
}

fn check_java_steps(window: &mut VisualTestContext) {
    window.update(|w, cx| w.draw(cx).clear(cx));
    let steps = window.debug_bounds("crash-steps").unwrap();
    window.update(|w, cx| {
        let nodes = accessibility_snapshots(w);
        for key in ["crash.check-java", "crash.choose-java", "crash.test-start"] {
            let label = tr(cx, key);
            let text = nodes
                .iter()
                .find(|node| node.visible() && node.value() == Some(label))
                .unwrap_or_else(|| panic!("Missing suggestion {key}"));
            assert_eq!(text.role(), Some(Role::Label));
            assert!(steps.contains(&text.bounds().center()), "{key}");
            assert!(text.bounds().right() <= steps.right(), "{key}");
            assert!(
                !nodes
                    .iter()
                    .any(|n| n.visible() && n.label() == Some(label))
            );
        }
        assert!(!nodes.iter().any(|node| {
            node.visible()
                && node.role() == Some(Role::ProgressIndicator)
                && node.label() == Some(tr(cx, "crash.guide"))
        }));
    });
}

#[test]
fn details_shows_read_only_steps_across_tabs_themes_and_reopening() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    wait_until(&mut window, "account selection", |_| {
        app.read(|cx| !view.read(cx).accounts.read(cx).account_selection_pending())
    });
    window.simulate_resize(size(px(1128.), px(720.)));
    fail_with_java(&view, &mut window);
    click(&mut window, "instances.view-list");
    wait_for(&mut window, "row-badge:Alpha");
    click(&mut window, "row-details:Alpha");
    window.run_until_parked();
    window.update(|w, cx| assert!(w.has_active_dialog(cx), "Details did not open"));
    wait_for(&mut window, "crash-split");
    let diagnosis = window.debug_bounds("crash-diagnosis").unwrap();
    let steps = window.debug_bounds("crash-steps").unwrap();
    assert!(diagnosis.right() <= steps.left());
    window.simulate_click(steps.center(), Modifiers::default());
    window.run_until_parked();
    check_java_steps(&mut window);
    app.update(|cx| Palette::Light.apply(cx));
    window.simulate_resize(size(px(640.), px(550.)));
    wait_for(&mut window, "crash-tab-body");
    assert!(window.debug_bounds("crash-steps").is_none());
    choose(&mut window, "crash.guide");
    check_java_steps(&mut window);
    check_languages_and_resize(&mut window);
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    window.update(|w, cx| assert!(!w.has_active_dialog(cx)));
    window.simulate_resize(size(px(1128.), px(720.)));
    click(&mut window, "row-details:Alpha");
    window.run_until_parked();
    window.update(|w, cx| assert!(w.has_active_dialog(cx), "Details did not open"));
    check_java_steps(&mut window);
    choose(&mut window, "crash.java");
    wait_for(&mut window, "instance-settings");
    app.quit();
}

fn check_languages_and_resize(window: &mut VisualTestContext) {
    use axlauncher_core::desktop::settings::LauncherLanguage;
    for language in [
        LauncherLanguage::SimplifiedChinese,
        LauncherLanguage::English,
    ] {
        window.update(|_, cx| crate::i18n::set_language(language, cx));
        check_compact_labels(window);
        choose(window, "crash.diagnosis");
        choose(window, "crash.guide");
        check_java_steps(window);
    }
    window.simulate_resize(size(px(1128.), px(720.)));
    wait_for(window, "crash-split");
    check_java_steps(window);
    window.simulate_resize(size(px(640.), px(550.)));
    wait_for(window, "crash-tab-body");
    check_java_steps(window);
}

fn check_compact_labels(window: &mut VisualTestContext) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        for key in ["crash.java", "crash.retry"] {
            let node = nodes
                .iter()
                .find(|n| n.visible() && n.label() == Some(tr(cx, key)))
                .unwrap_or_else(|| panic!("Missing {key}"));
            assert!(node.bounds().right() <= px(640.));
        }
    });
}

fn fail_with_java(
    view: &super::Entity<super::RootView>,
    window: &mut VisualTestContext,
) -> std::path::PathBuf {
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            let path = view
                .instances
                .entries()
                .find(|e| e.name() == "Alpha")
                .unwrap()
                .location()
                .directory()
                .to_owned();
            let attempt = Attempt::new(
                Some(EventScope::System),
                LaunchOutcome::Failed(LaunchFailureKind::JavaRequired(21)),
            );
            view.set_launch(
                &path,
                "1.21.11",
                Launch::JavaRequired {
                    major: 21,
                    reason: None,
                },
                Some(attempt),
                cx,
            );
            path
        })
    })
}

#[test]
fn tile_details_stays_in_the_library_and_cannot_act_on_a_new_attempt() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(960.), px(720.)));
    let path = fail_with_java(&view, &mut window);
    click(&mut window, "tile-details:Alpha");
    wait_for(&mut window, "crash-split");
    assert_eq!(app.read(|cx| view.read(cx).page), super::Page::Instances);
    check_java_steps(&mut window);

    fail_with_java(&view, &mut window);
    choose(&mut window, "crash.java");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("instance-settings").is_none());
    window.simulate_keystrokes("escape");
    click(&mut window, "tile-details:Alpha");
    wait_for(&mut window, "crash-split");
    check_java_steps(&mut window);
    window.simulate_keystrokes("escape");
    window.update(|w, cx| {
        view.update(cx, |view, cx| {
            view.set_launch(&path, "1.21.11", Launch::Exited, None, cx);
        });
        w.draw(cx).clear(cx);
    });
    assert!(window.debug_bounds("tile-details:Alpha").is_none());
    app.quit();
}
