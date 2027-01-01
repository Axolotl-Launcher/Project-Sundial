// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::RootView;
use axlauncher_ui::Entity;

#[test]
fn settings_categories_keep_the_theme_draft_and_fit_narrow_windows() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                crate::panel::RootView::new(crate::Startup::from_snapshot(snapshot), window, cx)
            })
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    let settings = element_bounds(&mut window, "navigate-settings");
    click_point(&mut window, settings.center());
    assert!(motion_override_bounds(&mut window).is_none());
    check_motion_widths(&mut window);
    select_standard_motion(&app, &mut window);
    select_light_theme(&mut window);
    visit_settings_tabs(&mut window);
    #[cfg(debug_assertions)]
    layout::assert_settings_motion(&app, &mut window);
    assert_motion_linkage(&app, &mut window);
    #[cfg(debug_assertions)]
    layout::assert_settings_search(&mut window, &view);
    assert_saved_drafts(&app, &view);
    app.quit();
    Ok(())
}

fn motion_override_bounds(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    window.update(|w, cx| w.draw(cx).clear(cx));
    window.debug_bounds("settings.motion.overridden")
}

fn check_motion_widths(window: &mut VisualTestContext) {
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(560.)));
        let motion = element_bounds(window, "settings.motion.standard");
        let save = element_bounds(window, "settings-save");
        assert!(motion.right() <= px(width));
        assert!(save.right() <= px(width));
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
        ("settings.general", "settings-save"),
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

fn assert_saved_drafts(app: &TestAppContext, view: &Entity<RootView>) {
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
