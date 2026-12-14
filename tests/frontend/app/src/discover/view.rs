// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{Element, RenderOnce, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

use super::*;
use axlauncher_core::desktop::content_catalog::SkipReason;
use axlauncher_core::desktop::events::DesktopLifecycle;

#[test]
fn separate_metadata_labels_have_distinct_accessibility_ids() {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (handle, _) = app.update(|cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            super::super::tests::test_discover(lifecycle.events(), window, cx)
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let identity = muted("modrinth · sodium", cx)
            .render(window, cx)
            .into_element()
            .id();
        let summary = muted("Rendering optimization", cx)
            .render(window, cx)
            .into_element()
            .id();
        assert!(identity.is_some() && summary.is_some());
        assert_ne!(identity, summary);

        assert_ne!(file_id("client.jar", 0), file_id("server.jar", 0));
        assert_ne!(file_id("client.jar", 0), file_id("client.jar", 1));
        let failed = Discover::source_notice(
            Provider::Modrinth,
            &SourceStatus::Failed("Offline.".into()),
            cx,
        )
        .unwrap()
        .render(window, cx)
        .into_element()
        .id();
        let skipped = Discover::source_notice(
            Provider::CurseForge,
            &SourceStatus::Skipped(SkipReason::MissingApiKey),
            cx,
        )
        .unwrap()
        .render(window, cx)
        .into_element()
        .id();
        assert_eq!(
            failed,
            Some(ElementId::from((
                ElementId::from("discover-source-notice"),
                "Modrinth"
            )))
        );
        assert_eq!(
            skipped,
            Some(ElementId::from((
                ElementId::from("discover-source-notice"),
                "CurseForge"
            )))
        );
        assert!(Discover::source_notice(Provider::BbsMc, &SourceStatus::Ok, cx).is_none());
    });
    app.quit();
}

#[test]
fn unbound_browsing_offers_the_target_and_layouts_without_a_capsule() {
    use axlauncher_core::desktop::{content_catalog::ProjectKind, settings::LauncherLanguage};
    use axlauncher_ui::{Palette, accessibility_snapshots};

    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let (handle, discover) = app.update(|cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            super::super::tests::test_discover(lifecycle.events(), window, cx)
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        assert_surface(window, cx);
        discover.update(cx, |view, cx| {
            view.select_kind(ProjectKind::Mod, window, cx);
            assert_eq!(view.kind(cx), ProjectKind::Mod);
            view.set_layout(super::super::presentation::ResultLayout::List, cx);
            assert!(view.presentation.layout() == super::super::presentation::ResultLayout::List);
        });
        assert_surface(window, cx);
    });
    let modes = [
        (Palette::Dark, LauncherLanguage::English),
        (Palette::Light, LauncherLanguage::SimplifiedChinese),
    ];
    for (palette, language) in modes {
        window.update(|window, cx| {
            palette.install(cx);
            crate::i18n::set_language(language, cx);
            assert_surface(window, cx);
        });
    }
    app.quit();

    fn assert_surface(window: &mut Window, cx: &mut App) {
        window.draw(cx).clear(cx);
        let snapshots = accessibility_snapshots(window);
        let present = |id: &str| {
            let id = ElementId::from(id.to_owned());
            snapshots.iter().any(|entry| entry.path().contains(&id))
        };
        assert!(present("discover-target"));
        assert!(present("discover-layout"));
        // Without an instance there is nothing to install, so no capsule.
        assert!(!present("content-cart-review-pending"));
        assert!(!present("modpack-panel-install"));
    }
}

#[test]
fn slash_moves_focus_from_the_results_to_the_search_field() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let (handle, discover) = app.update(|cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            super::super::tests::test_discover(lifecycle.events(), window, cx)
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let focus = discover.read(cx).focus.clone();
        focus.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    window.simulate_keystrokes("/");
    window.update(|window, cx| {
        let input = discover.read(cx).input.read(cx).focus_handle(cx);
        assert!(input.is_focused(window));
    });
    app.quit();
}
