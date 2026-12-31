// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::{RootView, home::home_window};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_storage::DataDir;
use axlauncher_ui::Entity;
use std::time::Instant;

pub(super) fn with_settings_data(
    run: impl FnOnce(&TestAppContext, &mut VisualTestContext, &Entity<RootView>, &DataDir),
) -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let (mut window, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(1128.), px(760.)));
    let settings = element_bounds(&mut window, "navigate-settings");
    click_point(&mut window, settings.center());
    window.update(|w, cx| w.draw(cx).clear(cx));
    run(&app, &mut window, &view, &data);
    app.quit();
    Ok(())
}

pub(super) fn wait_for_save(
    app: &TestAppContext,
    view: &Entity<RootView>,
    saved: impl Fn(&SettingsSnapshot) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        app.run_until_parked();
        if app.read(|cx| {
            let root = view.read(cx);
            root.appearance_saves.idle() && saved(root.settings.as_ref().unwrap())
        }) {
            break;
        }
        assert!(Instant::now() < end, "settings were not committed");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn settings_categories_persist_appearance_and_fit_narrow_windows() -> gpui::Result<()> {
    with_settings_data(|app, window, view, _| {
        window.simulate_resize(size(px(720.), px(560.)));
        assert!(motion_override_bounds(window).is_none());
        check_motion_widths(window);
        select_standard_motion(app, window);
        select_light_theme(window);
        visit_settings_tabs(window);
        #[cfg(debug_assertions)]
        layout::assert_settings_motion(app, window);
        assert_motion_linkage(app, window);
        #[cfg(debug_assertions)]
        layout::assert_settings_search(window, view);
        assert_saved_appearance(app, view);
    })
}

fn motion_override_bounds(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    window.update(|w, cx| w.draw(cx).clear(cx));
    window.debug_bounds("settings.motion.overridden")
}

fn check_motion_widths(window: &mut VisualTestContext) {
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(560.)));
        let motion = element_bounds(window, "settings.motion.standard");
        assert!(find_element_bounds(window, "settings-save").is_none());
        assert!(motion.right() <= px(width));
        if let Some(notice) = motion_override_bounds(window) {
            assert!(notice.right() <= px(width));
        }
    }
    window.simulate_resize(size(px(720.), px(800.)));
}

fn select_standard_motion(app: &TestAppContext, window: &mut VisualTestContext) {
    let motion_standard = element_bounds(window, "settings.motion.standard");
    click_point(window, motion_standard.center());
    app.read(|cx| {
        assert_eq!(
            axlauncher_ui::mode::motion_preference(cx),
            axlauncher_mode::MotionPreference::Standard
        );
        assert!(!axlauncher_ui::mode::mode_forces_reduced_motion(cx));
        assert!(!axlauncher_ui::mode::reduced_motion(cx));
    });
}

fn select_light_theme(window: &mut VisualTestContext) {
    let light = element_bounds(window, "settings.theme.light");
    click_point(window, light.center());
}

fn visit_settings_tabs(window: &mut VisualTestContext) {
    for (tab, item) in [
        ("instance-settings.runtime", "configure-global-memory"),
        ("settings.directories", "minecraft-roots-status"),
        ("connections.title", "connections.sakura"),
        ("settings.network", "download-connections"),
        ("settings.general", "settings.theme.dark"),
    ] {
        let category = element_bounds(window, tab);
        assert!(category.right() <= px(720.));
        click_point(window, category.center());
        let button = element_bounds(window, item);
        assert!(
            button.left() > category.right() && button.right() <= px(720.),
            "{item} {button:?}"
        );
    }
}

fn assert_motion_linkage(app: &TestAppContext, window: &mut VisualTestContext) {
    app.update(|cx| {
        axlauncher_ui::mode::set_mode(cx, axlauncher_mode::Mode::Balanced);
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Standard);
    });
    assert!(motion_override_bounds(window).is_none());
    app.read(|cx| {
        assert!(axlauncher_ui::mode::animation_enabled(cx));
        assert!(axlauncher_ui::mode::long_timers_enabled(cx));
        assert!(axlauncher_ui::mode::expensive_effects_enabled(cx));
    });
    app.update(|cx| {
        assert!(axlauncher_ui::mode::set_mode(
            cx,
            axlauncher_mode::Mode::Performance
        ));
    });
    assert!(motion_override_bounds(window).is_some());
    app.read(|cx| {
        assert!(axlauncher_ui::mode::mode_forces_reduced_motion(cx));
        assert!(axlauncher_ui::mode::reduced_motion(cx));
        assert!(!axlauncher_ui::mode::animation_enabled(cx));
        assert!(!axlauncher_ui::mode::long_timers_enabled(cx));
        assert!(!axlauncher_ui::mode::expensive_effects_enabled(cx));
    });
}

fn assert_saved_appearance(app: &TestAppContext, view: &Entity<RootView>) {
    wait_for_save(app, view, |saved| {
        saved.theme() == axlauncher_core::desktop::settings::ThemeChoice::Light
            && saved.motion_preference() == axlauncher_mode::MotionPreference::Standard
    });
    app.read(|cx| {
        assert_eq!(
            view.read(cx).theme,
            axlauncher_core::desktop::settings::ThemeChoice::Light
        );
        assert_eq!(
            view.read(cx).motion_preference,
            axlauncher_mode::MotionPreference::Standard
        );
    });
}
