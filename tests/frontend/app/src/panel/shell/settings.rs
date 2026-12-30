// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
    let overridden = |window: &mut VisualTestContext| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("settings.motion.overridden")
    };
    let settings = element_bounds(&mut window, "navigate-settings");
    click_point(&mut window, settings.center());
    assert!(overridden(&mut window).is_some());
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(560.)));
        let motion = element_bounds(&mut window, "settings.motion.standard");
        let save = element_bounds(&mut window, "settings-save");
        let notice = overridden(&mut window).unwrap();
        assert!(motion.right() <= px(width));
        assert!(save.right() <= px(width));
        assert!(notice.right() <= px(width));
    }
    window.simulate_resize(size(px(720.), px(560.)));
    let motion_standard = element_bounds(&mut window, "settings.motion.standard");
    click_point(&mut window, motion_standard.center());
    app.read(|cx| {
        assert_eq!(
            axlauncher_ui::mode::motion_preference(cx),
            axlauncher_mode::MotionPreference::Standard
        );
        assert!(axlauncher_ui::mode::mode_forces_reduced_motion(cx));
        assert!(axlauncher_ui::mode::reduced_motion(cx));
    });
    let light = element_bounds(&mut window, "settings.theme.light");
    click_point(&mut window, light.center());
    for (tab, item) in [
        ("instance-settings.runtime", "configure-global-memory"),
        ("settings.directories", "minecraft-roots-status"),
        ("connections.title", "connections.sakura"),
        ("settings.network", "download-connections"),
        ("settings.general", "settings-save"),
    ] {
        let category = element_bounds(&mut window, tab);
        assert!(category.right() <= px(720.));
        click_point(&mut window, category.center());
        let button = element_bounds(&mut window, item);
        assert!(
            button.left() > category.right() && button.right() <= px(720.),
            "{item} {button:?}"
        );
    }
    #[cfg(debug_assertions)]
    layout::assert_settings_motion(&app, &mut window);
    app.update(|cx| {
        axlauncher_ui::mode::set_mode(cx, axlauncher_mode::Mode::Balanced);
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Standard);
    });
    assert!(overridden(&mut window).is_none());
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
    assert!(overridden(&mut window).is_some());
    app.read(|cx| {
        assert!(axlauncher_ui::mode::mode_forces_reduced_motion(cx));
        assert!(axlauncher_ui::mode::reduced_motion(cx));
        assert!(!axlauncher_ui::mode::animation_enabled(cx));
        assert!(!axlauncher_ui::mode::long_timers_enabled(cx));
        assert!(!axlauncher_ui::mode::expensive_effects_enabled(cx));
    });
    #[cfg(debug_assertions)]
    layout::assert_settings_search(&mut window, &view);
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
    app.quit();
    Ok(())
}
