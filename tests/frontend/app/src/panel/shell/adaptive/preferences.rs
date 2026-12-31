// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::{SettingsRequest, SettingsSnapshot};
use axlauncher_ui::FontWeight;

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
fn separate_row_is_remembered_and_saved_with_the_appearance_draft() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, true);
        click(window, "navigation-separate");
        assert_eq!(bounds(window, "top-navigation").top(), TITLE_BAR_HEIGHT);
        position(window, false);
        assert!(find_element_bounds(window, "navigation-separate").is_none());
        assert_eq!(element_bounds(window, "main-sidebar").size.width, px(72.));
        position(window, true);
        click(window, "navigation-labels");
        let draft = app.read(|cx| view.read(cx).navigation_preferences);
        assert_eq!(draft.position, NavigationPosition::Top);
        assert!(draft.separate_row && !draft.show_labels);
        app.read(|cx| assert_ne!(view.read(cx).settings.as_ref().unwrap().navigation(), draft));
        click(window, "settings-save");
        wait_for_save(app, view, |snapshot| snapshot.navigation() == draft);
        click(window, "navigate-home");
        window.simulate_resize(size(px(720.), px(560.)));
        draw(window);
        let cover = bounds(window, "home-welcome-cover");
        let row = bounds(window, "top-navigation");
        assert_eq!(row.top(), TITLE_BAR_HEIGHT);
        assert_eq!(cover.top(), row.bottom());
        assert_eq!(cover.bottom(), px(560.));
        window.update(|w, cx| {
            let layout = PageLayout::new(w, cx);
            assert_eq!(layout.content_width() + layout.inset() * 2., px(720.));
        });
    })
}

fn wait_for_save(
    app: &TestAppContext,
    view: &Entity<RootView>,
    saved: impl Fn(&SettingsSnapshot) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        app.run_until_parked();
        if app.read(|cx| saved(view.read(cx).settings.as_ref().unwrap())) {
            break;
        }
        assert!(Instant::now() < end, "settings were not committed");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_language_commit_keeps_the_unsaved_sidebar_and_label_draft() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, false);
        click(window, "navigation-labels");
        let draft = app.read(|cx| view.read(cx).navigation_preferences);
        let language = view.update_in(window, |root, w, cx| {
            let before = root.settings.as_ref().unwrap().launcher_language();
            let language = match before {
                LauncherLanguage::English => LauncherLanguage::SimplifiedChinese,
                LauncherLanguage::SimplifiedChinese => LauncherLanguage::English,
            };
            let service = root.settings_client.as_ref().unwrap();
            root.submit_settings(
                "test.appearance-language",
                service.submit(SettingsRequest::LauncherLanguage(language)),
                |_, result, _, _| result.unwrap(),
                w,
                cx,
            );
            language
        });
        wait_for_save(app, view, |settings| {
            settings.launcher_language() == language
        });
        app.read(|cx| {
            assert_eq!(view.read(cx).navigation_preferences, draft);
            assert_eq!(
                NavigationLayout::current(cx),
                NavigationLayout::CompactSidebar
            );
            assert_eq!(
                view.read(cx)
                    .settings
                    .as_ref()
                    .unwrap()
                    .navigation()
                    .position,
                NavigationPosition::Top
            );
        });
        click(window, "settings-save");
        wait_for_save(app, view, |saved| saved.navigation() == draft);
    })
}

#[test]
fn appearance_heading_and_save_fit_both_languages_in_a_narrow_window() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        window.simulate_resize(size(px(640.), px(560.)));
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            app.update(|cx| crate::i18n::set_language(language, cx));
            position(window, true);
            check_heading(window);
            position(window, false);
            check_heading(window);
        }
    })
}

fn check_heading(window: &mut VisualTestContext) {
    let save = element_bounds(window, "settings-save");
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
    assert!(
        title.size.width >= text,
        "{title:?} needs {text:?}, button {save:?}"
    );
    assert!(title.right() <= save.left() && save.right() <= heading.right());
    assert!(title.bottom() <= heading.bottom());
    assert!(save.top() >= TITLE_BAR_HEIGHT);
    let switch = element_bounds(window, "navigation-labels");
    assert!(switch.right() <= heading.right() && switch.bottom() <= px(560.));
}
