// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::{SettingsClient, ThemeChoice};
use axlauncher_ui::{FontWeight, WindowExt};

#[test]
fn navigation_labels_filter_the_registered_sections_in_both_languages() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        let search = app.read(|cx| view.read(cx).settings_search.clone());
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            app.update(|cx| crate::i18n::set_language(language, cx));
            let query = app.read(|cx| crate::i18n::tr(cx, "settings.navigation.labels"));
            search.update_in(window, |input, w, cx| input.set_value(query, w, cx));
            draw(window);
            element_bounds(window, "navigation-labels");
            assert!(find_element_bounds(window, "settings.network").is_none());
        }
    })
}

#[test]
fn top_navigation_always_shares_the_title_bar_and_saves_its_labels() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, true);
        assert!(find_element_bounds(window, "navigation-separate").is_none());
        assert_eq!(bounds(window, "top-navigation").bottom(), TITLE_BAR_HEIGHT);
        position(window, false);
        assert!(find_element_bounds(window, "navigation-separate").is_none());
        assert_eq!(element_bounds(window, "main-sidebar").size.width, px(72.));
        position(window, true);
        click(window, "navigation-labels");
        let draft = app.read(|cx| view.read(cx).navigation_preferences);
        assert_eq!(draft.position, NavigationPosition::Top);
        assert!(!draft.show_labels);
        assert!(find_element_bounds(window, "settings-save").is_none());
        wait_for_save(app, view, |snapshot| snapshot.navigation() == draft);
        click(window, "navigate-home");
        window.simulate_resize(size(px(720.), px(560.)));
        draw(window);
        let cover = bounds(window, "home-welcome-cover");
        let row = bounds(window, "top-navigation");
        assert_eq!(row.top(), px(0.));
        assert_eq!(row.bottom(), TITLE_BAR_HEIGHT);
        assert_eq!(cover.top(), row.bottom());
        assert_eq!(cover.bottom(), px(554.));
        assert_eq!(cover.left(), px(6.));
        assert_eq!(cover.right(), px(714.));
        window.update(|w, cx| {
            let layout = PageLayout::new(w, cx);
            assert_eq!(layout.content_width() + layout.inset() * 2., px(708.));
        });
    })
}

#[test]
fn rapid_changes_survive_navigation_and_persist_the_last_choice() -> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        let lock = data
            .lock_document(axlauncher_storage::Document::Settings)
            .unwrap();
        position(window, false);
        click(window, "navigation-labels");
        let navigation = app.read(|cx| view.read(cx).navigation_preferences);
        click(window, "settings.theme.light");
        click(window, "settings.theme.dark");
        select_language(window, view, LauncherLanguage::SimplifiedChinese);
        select_language(window, view, LauncherLanguage::English);
        select_language(window, view, LauncherLanguage::SimplifiedChinese);
        app.read(|cx| {
            assert_eq!(
                crate::i18n::language(cx),
                LauncherLanguage::SimplifiedChinese
            );
            assert_eq!(view.read(cx).theme, ThemeChoice::Dark);
            assert_eq!(
                NavigationLayout::current(cx),
                NavigationLayout::CompactSidebar
            );
            assert!(view.read(cx).last_settings_commit.is_none());
        });
        click(window, "navigate-home");
        drop(lock);
        wait_for_save(app, view, |settings| {
            settings.launcher_language() == LauncherLanguage::SimplifiedChinese
                && settings.navigation() == navigation
                && settings.theme() == ThemeChoice::Dark
        });
        window.update(|w, cx| assert!(w.notifications(cx).is_empty()));
        let saved = SettingsClient::load(data).unwrap();
        assert_eq!(saved.navigation(), navigation);
        assert_eq!(saved.theme(), ThemeChoice::Dark);
        assert_eq!(
            saved.launcher_language(),
            LauncherLanguage::SimplifiedChinese
        );
        app.read(|cx| {
            assert_eq!(view.read(cx).navigation_preferences, navigation);
            assert_eq!(view.read(cx).theme, ThemeChoice::Dark);
            assert_eq!(
                NavigationLayout::current(cx),
                NavigationLayout::CompactSidebar
            );
        });
    })
}

fn select_language(
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    language: LauncherLanguage,
) {
    window.update(|_, cx| {
        let picker = view.read(cx).language_picker.clone();
        picker.update(cx, |_, cx| {
            cx.emit(axlauncher_ui::SelectEvent::Confirm(Some(language)))
        });
    });
}

#[test]
fn appearance_heading_fits_both_languages_in_a_narrow_window() -> gpui::Result<()> {
    with_shell(|_, window, view| {
        window.simulate_resize(size(px(640.), px(560.)));
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            select_language(window, view, language);
            position(window, true);
            check_heading(window);
            position(window, false);
            check_heading(window);
        }
    })
}

fn check_heading(window: &mut VisualTestContext) {
    assert!(find_element_bounds(window, "settings-save").is_none());
    let title = bounds(window, "page-title");
    let heading = bounds(window, "settings-heading");
    let text = window.update(|w, cx| {
        let mut style = w.text_style();
        style.font_weight = FontWeight::BOLD;
        let label = crate::i18n::tr(cx, "settings.general");
        w.text_system()
            .shape_line(label.into(), px(20.), &[style.to_run(label.len())], None)
            .width
    });
    assert!(title.size.width >= text, "{title:?} needs {text:?}");
    assert!(title.right() <= heading.right());
    assert!(title.bottom() <= heading.bottom());
    assert!(title.top() >= TITLE_BAR_HEIGHT);
    let switch = element_bounds(window, "navigation-labels");
    assert!(switch.right() <= heading.right() && switch.bottom() <= px(560.));
}

#[test]
fn an_unwritable_document_rolls_back_the_preview_and_allows_retry() -> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        let path = data.document(axlauncher_storage::Document::Settings);
        let original = std::fs::read(&path).unwrap();
        let malformed = b"{invalid";
        std::fs::write(&path, malformed).unwrap();
        let lock = data
            .lock_document(axlauncher_storage::Document::Settings)
            .unwrap();
        click(window, "settings.theme.light");
        assert_eq!(app.read(|cx| view.read(cx).theme), ThemeChoice::Light);
        drop(lock);
        wait_for_save(app, view, |saved| saved.theme() == ThemeChoice::Dark);
        assert_eq!(app.read(|cx| view.read(cx).theme), ThemeChoice::Dark);
        assert_eq!(std::fs::read(&path).unwrap(), malformed);
        window.update(|w, cx| assert_eq!(w.notifications(cx).len(), 1));
        std::fs::write(&path, original).unwrap();
        click(window, "navigation-labels");
        wait_for_save(app, view, |saved| !saved.navigation().show_labels);
        window.update(|w, cx| assert_eq!(w.notifications(cx).len(), 1));
        click(window, "settings.theme.light");
        wait_for_save(app, view, |saved| saved.theme() == ThemeChoice::Light);
        app.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|w, cx| assert!(w.notifications(cx).is_empty()));
        assert_eq!(
            SettingsClient::load(data).unwrap().theme(),
            ThemeChoice::Light
        );
    })
}

#[test]
fn reselecting_a_fallback_removes_only_the_requested_override() -> gpui::Result<()> {
    with_settings_data(|app, window, view, data| {
        let path = data.document(axlauncher_storage::Document::Settings);
        let raw = serde_json::json!({"accent":{"rgb":false,"atmosphere":"future"},"theme":42});
        std::fs::write(&path, raw.to_string()).unwrap();
        click(window, "navigation-labels");
        wait_for_save(app, view, |saved| !saved.navigation().show_labels);
        let read =
            || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read()["accent"], raw["accent"]);
        click(window, "settings.accent.pink");
        wait_for_save(app, view, |_| true);
        assert_eq!(read()["accent"], serde_json::json!({"atmosphere":"future"}));
        assert_eq!(read()["theme"], 42);
        click(window, "settings.accent.reset");
        wait_for_save(app, view, |saved| !saved.accent_needs_reset());
        click(window, "settings.theme.dark");
        wait_for_save(app, view, |_| true);
        assert_eq!(
            read(),
            serde_json::json!({"navigation":{"show_labels":false}})
        );
    })
}
