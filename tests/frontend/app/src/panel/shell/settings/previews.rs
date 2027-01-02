// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::{SettingsClient, ThemeChoice};
use gpui::WindowAppearance;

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
    let system = element_bounds(window, "settings.theme.system");
    assert_eq!(left.top(), top.top());
    assert_eq!(left.left(), light.left());
    assert_eq!(top.right(), system.right());
    assert_eq!(dark.top(), system.top());
    assert!(dark.right() < light.left() && light.right() < system.left());
    assert!(left.size.height < px(96.) && left.bottom() < dark.top());
    assert!(left.right() < top.left() && top.right() <= px(width));
    assert!(find_element_bounds(window, "default-game-language").is_none());
    element_bounds(window, "game-language-follow");
    check_preview_frames(window, [left, top, dark, light, system]);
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

fn check_preview_frames(window: &mut VisualTestContext, cards: [Bounds<Pixels>; 5]) {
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
        for card in cards {
            assert_eq!(card.size.width, px(84.));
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
                [px(14.).scale(scale); 4],
                "appearance frame at {bounds:?}"
            );
        }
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
                    && quad.bounds.size == size(px(4.), px(4.)).scale(scale)
            })
            .map(|quad| quad.bounds.origin)
            .collect::<Vec<_>>();
        marks.dedup();
        assert_eq!(marks.len(), 3, "{marks:?}");
        assert_eq!(marks[0].x == marks[1].x, !horizontal);
        assert_eq!(marks[0].y == marks[1].y, horizontal);
    });
}

#[test]
fn system_uses_the_current_window_and_tracks_changes_without_overwriting_the_choice()
-> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        click_accent(window, "settings.accent.teal");
        click_accent(window, "settings.theme.system");
        wait_for_save(app, view, |s| {
            s.theme() == ThemeChoice::System && s.accent().rgb == [0, 135, 127]
        });
        let initial = window.update(|w, _| w.appearance());
        assert_eq!(
            app.read(Palette::current),
            crate::palette_for(ThemeChoice::System, initial)
        );
        check_system_changes(app, window, view);
        assert_eq!(
            SettingsClient::load(data).unwrap().theme(),
            ThemeChoice::System
        );
        click_accent(window, "settings.theme.dark");
        wait_for_save(app, view, |s| s.theme() == ThemeChoice::Dark);
        view.update(window, |root, cx| {
            root.system_appearance_changed(WindowAppearance::Light, cx)
        });
        assert_eq!(app.read(Palette::current), Palette::Dark);
        select_light_theme(window);
        view.update(window, |root, cx| {
            root.system_appearance_changed(WindowAppearance::Dark, cx)
        });
        assert_eq!(app.read(Palette::current), Palette::Light);
    })
}

#[test]
fn system_preview_splits_from_dark_lower_left_to_light_upper_right() -> gpui::Result<()> {
    use axlauncher_ui::{linear_color_stop, linear_gradient, rgb};
    with_settings_data(|_, window, _, _| {
        let card = element_bounds(window, "settings.theme.system");
        let split = linear_gradient(
            45.,
            linear_color_stop(rgb(0x11101D), 0.495),
            linear_color_stop(rgb(0xFFFFFF), 0.505),
        );
        window.update(|w, _| {
            let bounds = card.scale(w.scale_factor());
            assert!(
                w.painted_quads()
                    .iter()
                    .any(|quad| bounds.contains(&quad.bounds.center()) && quad.background == split)
            );
        });
    })
}

fn check_system_changes(
    app: &TestAppContext,
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
) {
    for (appearance, palette) in [
        (WindowAppearance::Dark, Palette::Dark),
        (WindowAppearance::Light, Palette::Light),
        (WindowAppearance::VibrantDark, Palette::Dark),
        (WindowAppearance::VibrantLight, Palette::Light),
    ] {
        view.update(window, |root, cx| {
            root.system_appearance_changed(appearance, cx)
        });
        assert_eq!(app.read(Palette::current), palette);
        let accent = Accent {
            rgb: [0, 135, 127],
            atmosphere: false,
        };
        assert_eq!(app.read(AccentPreview::current), accent.preview(palette));
        assert!(app.read(|cx| view.read(cx).appearance_saves.idle()));
    }
}

#[test]
fn separators_connect_each_appearance_label_to_its_control() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::LauncherLanguage;
    with_settings_data(|app, window, _, _| {
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            app.update(|cx| crate::i18n::set_language(language, cx));
            check_row_boundaries(window, 640.);
            check_row_boundaries(window, 1128.);
        }
    })
}

fn check_row_boundaries(window: &mut VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(1024.)));
    let theme = element_bounds(window, "settings.theme.system");
    let rows = [
        theme,
        element_bounds(window, "settings.accent.reset"),
        appearance_tab(window, "settings.accent.atmosphere"),
        appearance_tab(window, "settings.motion.standard"),
        element_bounds(window, "launcher-language"),
        element_bounds(window, "game-language-follow"),
    ];
    window.update(|w, cx| {
        let scale = w.scale_factor();
        let lines = w
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                [Some(cx.theme().border), Some(cx.theme().input)]
                    .contains(&quad.background.as_solid())
            })
            .map(|quad| quad.content_mask.bounds.intersect(&quad.bounds))
            .filter(|bounds| {
                bounds.size.height == px(1.).scale(scale)
                    && bounds.size.width > px(260.).scale(scale)
                    && bounds.right() == theme.right().scale(scale)
            })
            .collect::<Vec<_>>();
        for pair in rows.windows(2) {
            let [above, below] = [pair[0], pair[1]];
            assert!(above.bottom() < below.top(), "{above:?} and {below:?}");
            assert!(
                lines
                    .iter()
                    .any(|line| line.top() > above.bottom().scale(scale)
                        && line.bottom() < below.top().scale(scale)),
                "no full-width rule between {above:?} and {below:?} in {lines:?}"
            );
        }
    });
}
