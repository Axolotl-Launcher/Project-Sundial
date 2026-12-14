// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{Element, RenderOnce, WindowOptions, kit, size};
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
    use axlauncher_ui::Palette;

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
        assert_catalog_surface(window, cx);
        discover.update(cx, |view, cx| {
            view.select_kind(ProjectKind::Mod, window, cx);
            assert_eq!(view.kind(cx), ProjectKind::Mod);
            view.set_layout(super::super::presentation::ResultLayout::List, cx);
            assert!(view.presentation.layout() == super::super::presentation::ResultLayout::List);
        });
        assert_catalog_surface(window, cx);
    });
    let modes = [
        (Palette::Dark, LauncherLanguage::English),
        (Palette::Light, LauncherLanguage::SimplifiedChinese),
    ];
    for (palette, language) in modes {
        window.simulate_resize(size(px(638.), px(516.)));
        window.update(|window, cx| {
            palette.install(cx);
            crate::i18n::set_language(language, cx);
            assert_catalog_surface(window, cx);
        });
    }
    app.quit();
}

fn assert_catalog_surface(window: &mut Window, cx: &mut App) {
    window.draw(cx).clear(cx);
    let snapshots = axlauncher_ui::accessibility_snapshots(window);
    let bound = |id: &str| {
        let id = ElementId::from(id.to_owned());
        snapshots
            .iter()
            .find(|entry| entry.path().contains(&id))
            .map(|entry| entry.bounds())
    };
    let target = bound("discover-target").unwrap();
    let layout = bound("discover-layout").unwrap();
    assert!(target.right() <= window.viewport_size().width - PAGE_INSET);
    for kind in [
        "modpack",
        "mod",
        "resource-pack",
        "shader",
        "data-pack",
        "more",
    ] {
        let kind = bound(&format!("catalog-kind-{kind}")).unwrap();
        assert!(kind.right() <= layout.left());
        assert!(kind.bottom() <= target.top());
    }
    // Without an instance there is nothing to install, so no capsule.
    assert!(bound("content-cart-review-pending").is_none());
    assert!(bound("modpack-panel-install").is_none());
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
