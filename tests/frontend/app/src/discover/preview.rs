// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{WindowOptions, kit, point, px};
use gpui::{TestAppContext, VisualTestContext};

fn origin(source: Provider, id: &str) -> PreviewOrigin {
    PreviewOrigin {
        source,
        id: id.into(),
        name: id.into(),
        summary: None,
    }
}

#[test]
fn a_preview_matches_its_project_and_confirmed_equivalents_only() {
    let counterpart = (Provider::CurseForge, "394468".to_owned());
    let sodium = |origin: PreviewOrigin| {
        origin.identifies(Provider::Modrinth, "AANobbMI", Some(&counterpart))
    };
    assert!(sodium(origin(Provider::Modrinth, "AANobbMI")));
    assert!(sodium(origin(Provider::CurseForge, "394468")));
    // The same identifier on another source is a different project.
    assert!(!sodium(origin(Provider::CurseForge, "AANobbMI")));
    assert!(!sodium(origin(Provider::Modrinth, "394468")));
    assert!(!origin(Provider::CurseForge, "394468").identifies(
        Provider::Modrinth,
        "AANobbMI",
        None
    ));
}

fn with_discover(run: impl FnOnce(&mut Discover, &mut Window, &mut Context<'_, Discover>)) {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (handle, discover) = app.update(|cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            super::super::tests::test_discover(lifecycle.events(), window, cx)
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| run(view, window, cx));
    });
    app.quit();
}

#[test]
fn suggestion_expands_before_the_first_search_and_returns_to_empty_results() {
    with_discover(|view, window, cx| {
        view.open_preview(origin(Provider::Modrinth, "AANobbMI"), window, cx);
        assert!(view.output.is_none());
        view.expand_preview(window, cx);
        assert!(view.preview.is_none());
        assert!(view.stashed.is_some());
        assert!(view.request.is_some());
        view.leave_full_page(false, window, cx);
        assert!(view.stashed.is_none());
        assert!(view.request.is_none());
        assert!(view.output.is_none());
    });
}

#[test]
fn full_page_scrolling_preserves_the_results_position_on_both_return_paths() {
    with_discover(|view, window, cx| {
        let results = point(px(0.), px(-584.));
        view.catalog_scroll().set_offset(results);
        view.open_preview(origin(Provider::Modrinth, "AANobbMI"), window, cx);
        for reopen in [true, false] {
            view.expand_preview(window, cx);
            assert_eq!(view.catalog_scroll().offset().y, px(0.));
            view.catalog_scroll().set_offset(point(px(0.), px(-170.)));
            view.leave_full_page(reopen, window, cx);
            assert_eq!(view.catalog_scroll().offset(), results);
            assert_eq!(view.preview.is_some(), reopen);
        }
    });
}
