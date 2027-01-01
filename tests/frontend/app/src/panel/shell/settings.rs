// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::{RootView, home::home_window};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_storage::DataDir;
use axlauncher_ui::{Accent, AccentPreview, ActiveTheme, Entity};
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

fn appearance_tab(window: &mut VisualTestContext, key: &'static str) -> Bounds<Pixels> {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let label = crate::i18n::tr(cx, key);
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.role() == Some(Role::Tab) && node.label() == Some(label))
            .unwrap_or_else(|| panic!("missing appearance tab {label}"))
            .bounds()
    })
}

fn check_motion_widths(window: &mut VisualTestContext) {
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(560.)));
        let motion = appearance_tab(window, "settings.motion.standard");
        assert!(find_element_bounds(window, "settings-save").is_none());
        assert!(motion.right() <= px(width));
        if let Some(notice) = motion_override_bounds(window) {
            assert!(notice.right() <= px(width));
        }
    }
    window.simulate_resize(size(px(720.), px(800.)));
}

fn select_standard_motion(app: &TestAppContext, window: &mut VisualTestContext) {
    let motion_standard = appearance_tab(window, "settings.motion.standard");
    assert!(motion_standard.bottom() <= px(800.), "{motion_standard:?}");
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

#[test]
fn navigation_previews_align_with_themes_and_switch_the_selected_card() -> gpui::Result<()> {
    with_settings_data(|app, window, view, _| {
        for width in [640., 1128.] {
            check_navigation_previews(app, window, view, width);
        }
    })
}

fn check_navigation_previews(
    app: &TestAppContext,
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    width: f32,
) {
    window.simulate_resize(size(px(width), px(1024.)));
    let left = element_bounds(window, "settings.navigation.left");
    let top = element_bounds(window, "settings.navigation.top");
    let dark = element_bounds(window, "settings.theme.dark");
    let light = element_bounds(window, "settings.theme.light");
    assert_eq!(left.top(), top.top());
    assert_eq!(left.left(), dark.left());
    assert_eq!(left.right(), dark.right());
    assert_eq!(top.left(), light.left());
    assert_eq!(top.right(), light.right());
    assert!(left.size.height > px(100.) && left.bottom() < dark.top());
    assert!(left.right() < top.left() && top.right() <= px(width));
    assert!(find_element_bounds(window, "default-game-language").is_none());
    element_bounds(window, "game-language-follow");
    let category = element_bounds(window, "settings.general");
    window.update(|w, cx| {
        let scale = w.scale_factor();
        let quads = w.painted_quads();
        assert!(
            quads.iter().any(|quad| {
                quad.bounds == category.scale(scale)
                    && quad.background.as_solid() == Some(cx.theme().sidebar_accent)
                    && quad.corner_radii.top_left == px(8.).scale(scale)
            }),
            "selected settings category should use menu corners"
        );
        for card in [left, top, dark, light] {
            let bounds = card.scale(scale);
            let frame = quads
                .iter()
                .find(|quad| quad.bounds == bounds && quad.border_widths.top == px(2.).scale(scale))
                .unwrap_or_else(|| panic!("missing appearance frame at {bounds:?}"));
            let radii = frame.corner_radii;
            assert_eq!(
                [
                    radii.top_left,
                    radii.top_right,
                    radii.bottom_right,
                    radii.bottom_left
                ],
                [px(20.).scale(scale); 4],
                "appearance frame at {bounds:?}"
            );
        }
    });
    check_preview_marks(window, left, false);
    check_preview_marks(window, top, true);
    for id in ["settings.navigation.left", "settings.navigation.top"] {
        let choice = element_bounds(window, id);
        click_point(window, choice.center());
        check_selected_card(window, id);
    }
    wait_for_save(app, view, |saved| {
        saved.navigation().position == axlauncher_core::desktop::settings::NavigationPosition::Top
    });
}

fn check_selected_card(window: &mut VisualTestContext, active: &'static str) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let snapshots = accessibility_snapshots(w);
        for id in ["settings.navigation.left", "settings.navigation.top"] {
            let key = ElementId::from(id);
            let choice = snapshots
                .iter()
                .find(|s| s.path().last() == Some(&key))
                .unwrap();
            assert_eq!(choice.role(), Some(Role::Button));
            assert_eq!(choice.checked(), Some(id == active));
            assert_eq!(choice.label(), Some(crate::i18n::tr(cx, id)));
        }
    });
}

fn check_preview_marks(window: &mut VisualTestContext, card: Bounds<Pixels>, horizontal: bool) {
    window.update(|w, _| {
        let scale = w.scale_factor();
        let quads = w.painted_quads();
        let mut marks = quads
            .iter()
            .filter(|quad| {
                card.scale(scale).contains(&quad.bounds.center())
                    && quad.bounds.size == size(px(12.), px(12.)).scale(scale)
            })
            .map(|quad| quad.bounds.origin)
            .collect::<Vec<_>>();
        marks.dedup();
        assert_eq!(marks.len(), 4, "{marks:?}");
        assert_eq!(marks[0].x == marks[1].x, !horizontal);
        assert_eq!(marks[0].y == marks[1].y, horizontal);
    });
}

#[test]
fn read_only_appearance_prevents_edits_and_keeps_the_selected_motion_tab() -> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        window.simulate_resize(size(px(1128.), px(1024.)));
        view.update(window, |root, cx| {
            root.settings_client = None;
            cx.notify();
        });
        let tab = appearance_tab(window, "settings.motion.reduced");
        click_point(window, tab.center());
        let light = element_bounds(window, "settings.theme.light");
        click_point(window, light.center());
        click_accent(window, "settings.accent.violet");
        click_accent(window, "settings.accent.custom");
        assert!(find_element_bounds(window, "accent-apply").is_none());
        assert_eq!(app.read(|cx| view.read(cx).accent), Default::default());
        check_disabled_motion_tabs(window);
        app.read(|cx| {
            let root = view.read(cx);
            assert!(root.appearance_saves.idle());
            assert_eq!(
                root.theme,
                axlauncher_core::desktop::settings::ThemeChoice::Dark
            );
            assert_eq!(
                root.motion_preference,
                axlauncher_mode::MotionPreference::System
            );
        });
        let saved = axlauncher_core::desktop::settings::SettingsClient::load(data).unwrap();
        assert_eq!(
            saved.theme(),
            axlauncher_core::desktop::settings::ThemeChoice::Dark
        );
    })
}

fn check_disabled_motion_tabs(window: &mut VisualTestContext) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        for key in [
            "settings.motion.system",
            "settings.motion.reduced",
            "settings.motion.standard",
        ] {
            let label = crate::i18n::tr(cx, key);
            let tab = nodes
                .iter()
                .find(|node| node.role() == Some(Role::Tab) && node.label() == Some(label))
                .unwrap();
            assert_eq!(tab.disabled(), Some(true));
            assert_eq!(tab.selected(), Some(key == "settings.motion.system"));
        }
    });
}

fn click_accent(window: &mut VisualTestContext, id: &'static str) {
    let bounds = element_bounds(window, id);
    click_point(window, bounds.center());
    window.run_until_parked();
}

#[test]
fn accent_presets_tint_and_reset_follow_theme_changes() -> gpui::Result<()> {
    const WINDOWS_MAIN_STACK: usize = 1024 * 1024;
    std::thread::Builder::new()
        .stack_size(WINDOWS_MAIN_STACK)
        .spawn(exercise_accent_settings)?
        .join()
        .expect("settings on the Windows main thread stack")
}

fn exercise_accent_settings() -> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        window.simulate_resize(size(px(720.), px(900.)));
        let custom = element_bounds(window, "settings.accent.custom");
        assert!(custom.right() <= px(720.));
        click_accent(window, "settings.accent.teal");
        let tab = appearance_tab(window, "settings.accent.atmosphere");
        click_point(window, tab.center());
        let choice = Accent {
            rgb: [0, 135, 127],
            atmosphere: true,
        };
        assert_eq!(
            app.read(AccentPreview::current),
            choice.preview(Palette::Dark)
        );
        select_light_theme(window);
        assert_eq!(
            app.read(AccentPreview::current),
            choice.preview(Palette::Light)
        );
        wait_for_save(app, view, |s| {
            s.accent().atmosphere && s.accent().rgb == choice.rgb
        });
        let saved = axlauncher_core::desktop::settings::SettingsClient::load(data).unwrap();
        assert_eq!(crate::accent_for(saved.accent()), choice);
        click_accent(window, "settings.accent.reset");
        wait_for_save(app, view, |s| s.accent() == Default::default());
        assert_eq!(
            app.read(AccentPreview::current),
            Accent::default().preview(Palette::Light)
        );
    })
}

#[test]
fn accent_dialog_keeps_drafts_local_and_commits_only_valid_input() -> gpui::Result<()> {
    with_settings_data(|app, window, view, _| {
        let initial = app.read(AccentPreview::current);
        click_accent(window, "settings.accent.custom");
        element_bounds(window, "accent-apply");
        window.simulate_keystrokes("secondary-a 1 2 3 4 5 6");
        assert_eq!(app.read(AccentPreview::current), initial);
        click_accent(window, "accent-cancel");
        assert!(app.read(|cx| view.read(cx).appearance_saves.idle()));
        assert_eq!(app.read(AccentPreview::current), initial);
        click_accent(window, "settings.accent.custom");
        element_bounds(window, "accent-apply");
        window.simulate_keystrokes("secondary-a 0 0 x enter");
        click_accent(window, "accent-apply");
        assert_eq!(app.read(AccentPreview::current), initial);
        element_bounds(window, "accent-apply");
        window.simulate_keystrokes("secondary-a 1 2 3 4 5 6");
        click_accent(window, "accent-apply");
        let value = [0x12, 0x34, 0x56];
        assert_eq!(app.read(|cx| view.read(cx).accent.rgb), value);
        wait_for_save(app, view, |s| s.accent().rgb == value);
        app.read(|cx| assert_eq!(view.read(cx).recent_accents, [value]));
        assert_ne!(app.read(AccentPreview::current), initial);
    })
}

#[test]
fn accent_picker_drag_updates_both_axes_and_escape_discards_changes() -> gpui::Result<()> {
    with_settings_data(|app, window, view, _| {
        click_accent(window, "settings.accent.custom");
        element_bounds(window, "accent-apply");
        let hue = window.debug_bounds("color-hue").unwrap();
        click_point(window, hue.center());
        let plane = window.debug_bounds("color-saturation").unwrap();
        window.simulate_event(MouseDownEvent {
            position: plane.origin + gpui::point(px(10.), px(10.)),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        window.simulate_event(MouseMoveEvent {
            position: plane.center(),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        });
        window.simulate_event(MouseUpEvent {
            position: plane.center(),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        assert_eq!(app.read(|cx| view.read(cx).accent), Default::default());
        click_accent(window, "accent-apply");
        let choice = app.read(|cx| view.read(cx).accent);
        assert_eq!(choice.rgb, [64, 128, 128]);
        wait_for_save(app, view, |s| s.accent() == choice);
        click_accent(window, "settings.accent.custom");
        element_bounds(window, "accent-apply");
        window.simulate_resize(size(px(720.), px(560.)));
        let apply = element_bounds(window, "accent-apply");
        assert!(apply.bottom() < px(560.), "{apply:?}");
        assert!(window.debug_bounds("recent-accent-0").is_some());
        window.simulate_keystrokes("secondary-a a a b b c c escape");
        window.run_until_parked();
        assert!(find_element_bounds(window, "accent-apply").is_none());
        assert_eq!(app.read(|cx| view.read(cx).accent), choice);
    })
}
