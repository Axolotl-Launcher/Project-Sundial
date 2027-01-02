// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{ElementId, Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn jumps_and_appends_preserve_the_order_of_visited_pages() {
    let mut pages = Pages::new(vec![1], None);
    for number in 2..=10 {
        pages.append(vec![number], None);
    }
    for number in [3, 1, 9, 6, 2] {
        assert!(pages.visit(number));
        assert_eq!(pages.numbered_items(), (number, [number].as_slice()));
        assert_eq!(pages.reachable(), 10);
    }
    for invalid in [0, 2, 11, usize::MAX] {
        assert!(!pages.visit(invalid));
    }
    pages.append(vec![11], None);
    assert_eq!(pages.number(), 11);
    for number in (1..=10).rev() {
        assert!(pages.visit(number));
        assert_eq!(pages.numbered_items(), (number, [number].as_slice()));
    }
    assert!(pages.visit(11));
    assert_eq!(pages.numbered_items(), (11, [11].as_slice()));
}

fn batch(status: SourceStatus) -> SearchBatch {
    SearchBatch {
        items: Vec::new(),
        sources: vec![(Provider::Modrinth, status)],
        total: 0,
        offset: 0,
    }
}

#[test]
fn cached_pages_keep_the_latest_count_through_failure_and_an_empty_final_batch() {
    let results = |total| SearchBatch {
        total,
        ..batch(SourceStatus::Ok)
    };
    let mut pages = Pages::new(results(42), None);
    pages.append(results(39), None);
    pages.append(results(37), None);
    assert!(pages.visit(1));
    assert_eq!(pages.result_count().1, 37);
    let failed = batch(SourceStatus::Failed("offline".into()));
    assert!(matches!(
        pages.skip_search_batch(failed, None, 4, 4),
        PageTurn::Failed(4, _)
    ));
    assert_eq!(pages.result_count().1, 37);
    assert_eq!(pages.sources(), &[(Provider::Modrinth, SourceStatus::Ok)]);
    assert!(matches!(
        pages.skip_search_batch(results(36), None, 4, 4),
        PageTurn::Idle
    ));
    for number in [1, 3, 2] {
        pages.visit(number);
        assert_eq!(pages.result_count().1, 36);
    }
}

#[test]
fn an_inherited_failure_does_not_offer_an_endless_retry() {
    let failure = || batch(SourceStatus::Failed("offline".into()));
    let mut pages = Pages::new(batch(SourceStatus::Ok), None);
    assert_eq!(pages.new_failure(&failure()).as_deref(), Some("offline"));
    pages.append(failure(), None);
    assert!(pages.visit(1));
    assert_eq!(pages.new_failure(&failure()), None);
    assert!(matches!(pages.skip_empty(None), PageTurn::Idle));
    assert_eq!((pages.number(), pages.reachable()), (1, 2));
}

fn populate(view: &mut Discover, cx: &mut Context<'_, Discover>) {
    let mut pages = Pages::new(batch(SourceStatus::Ok), None);
    for _ in 2..=12 {
        pages.append(batch(SourceStatus::Ok), None);
    }
    view.output = Some(Output::Search {
        term: "mods".to_owned(),
        kind: view.kind(cx),
        order: view.order,
        pages: Box::new(pages),
        images: view.renderer.cover_images(cx),
    });
    cx.notify();
}

fn search_pages(view: &mut Discover) -> &mut Pages<SearchBatch> {
    let Some(Output::Search { pages, .. }) = &mut view.output else {
        panic!("expected search results")
    };
    pages
}

fn assert_page_three(window: &mut VisualTestContext) {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        for number in [2, 3, 4, 5, 23] {
            let id = ElementId::named_usize("catalog-page", number);
            let node = nodes
                .iter()
                .find(|node| node.path().contains(&id))
                .unwrap_or_else(|| panic!("missing page {number}"));
            assert_eq!(node.checked(), Some(number == 3));
        }
    });
}

#[test]
fn page_three_shows_the_last_page_for_every_source_before_it_is_loaded() -> gpui::Result<()> {
    use super::super::SearchScope;
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_124 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_124, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1000.), px(540.)));
    for scope in [SearchScope::All, SearchScope::Only(Provider::Modrinth)] {
        discover.update(&mut window, |view, cx| {
            view.scope = scope;
            populate(view, cx);
            let pages = search_pages(view);
            pages.discard_after(3);
            let page = pages.loaded.get_mut(&3).unwrap();
            page.offset = 48;
            page.total = 368;
            assert_eq!(view.page_numbers(), Some((3, 23)));
        });
        assert_page_three(&mut window);
    }
    app.quit();
    Ok(())
}

#[test]
fn a_large_gap_accepts_a_typed_page_without_rendering_thousands_of_items() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_155 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_155, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(638.), px(516.)));
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            populate(view, cx);
            let pages = search_pages(view);
            pages.insert(731, batch(SourceStatus::Ok), None);
            pages.insert(6000, batch(SourceStatus::Ok), None);
            pages.visit(3);
        })
    });
    click(&mut window, ("catalog-pages-gap", 5usize));
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        assert_eq!(
            nodes
                .iter()
                .filter(|node| node.role() == Some(gpui::Role::MenuItem))
                .count(),
            5
        );
    });
    window.simulate_keystrokes("7 3 1 enter");
    app.read(|cx| assert_eq!(discover.read(cx).page_numbers(), Some((731, 6000))));
    click(&mut window, ElementId::named_usize("catalog-page", 6000));
    assert_disabled(&mut window, "catalog-next-page");
    click(&mut window, "catalog-first-page");
    app.read(|cx| assert_eq!(discover.read(cx).page_numbers(), Some((1, 6000))));
    app.quit();
    Ok(())
}

fn click(window: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    let center = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        let button = nodes
            .iter()
            .find(|node| node.path().contains(&id))
            .unwrap_or_else(|| panic!("missing button {id:?}"));
        assert_ne!(button.disabled(), Some(true));
        let bounds = button.bounds();
        assert!(bounds.left() >= px(0.) && bounds.right() <= window.viewport_size().width);
        assert!(bounds.top() >= px(0.) && bounds.bottom() <= window.viewport_size().height);
        bounds.center()
    });
    window.simulate_click(center, gpui::Modifiers::default());
}

fn assert_disabled(window: &mut VisualTestContext, id: &'static str) {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let id = ElementId::from(id);
        let nodes = accessibility_snapshots(window);
        let button = nodes
            .iter()
            .find(|node| node.path().contains(&id))
            .expect("page control");
        assert_eq!(button.disabled(), Some(true));
        let inset = window.viewport_size().height - button.bounds().center().y;
        assert!((px(26.)..=px(28.)).contains(&inset), "{inset:?}");
    });
}

#[test]
fn compact_pager_navigates_cached_pages_and_opens_the_gap_above_the_footer() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_233 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_233, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(638.), px(516.)));
    window.update(|_, cx| discover.update(cx, populate));
    let check = |number| {
        app.read(|cx| {
            let view = discover.read(cx);
            assert_eq!(view.page_numbers(), Some((number, 12)));
            assert!(view.request.is_none());
        })
    };
    assert_disabled(&mut window, "catalog-next-page");
    click(&mut window, "catalog-previous-page");
    check(11);
    click(&mut window, "catalog-first-page");
    check(1);
    assert_disabled(&mut window, "catalog-previous-page");
    click(&mut window, "catalog-next-page");
    check(2);
    click(&mut window, ("catalog-pages-gap", 5usize));
    click(&mut window, ("catalog-jump", 7usize));
    check(7);
    window.simulate_resize(size(px(1350.), px(780.)));
    click(&mut window, ElementId::named_usize("catalog-page", 12));
    check(12);
    assert_disabled(&mut window, "catalog-next-page");
    app.quit();
    Ok(())
}

#[test]
fn cancelling_or_retrying_a_turn_keeps_the_displayed_page_until_success() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_273 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_273, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            populate(view, cx);
            view.go_to_page(2, window, cx);
            view.page_turn = PageTurn::Loading(5);
            view.request = Some(super::super::tests::pending_lookup(view.input_query(cx)));
            view.go_to_page(5, window, cx);
            assert_eq!(view.page_numbers(), Some((2, 12)));
        });
    });
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let current = ElementId::named_usize("catalog-page", 2);
        assert!(
            accessibility_snapshots(window)
                .iter()
                .any(|node| { node.path().contains(&current) && node.checked() == Some(true) })
        );
    });
    click(&mut window, "catalog-cancel-page");
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            assert!(view.request.is_none());
            assert!(matches!(view.page_turn, PageTurn::Idle));
            assert_eq!(view.page_numbers(), Some((2, 12)));
            view.page_turn = PageTurn::Failed(7, "offline".into());
            cx.notify();
        });
    });
    click(&mut window, "catalog-next-page");
    app.read(|cx| assert_eq!(discover.read(cx).page_numbers(), Some((7, 12))));
    app.quit();
    Ok(())
}

#[test]
fn leaving_project_details_restores_the_page_and_only_turning_resets_scroll() -> gpui::Result<()> {
    use axlauncher_ui::point;
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_321 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_321, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            populate(view, cx);
            view.go_to_page(6, window, cx);
            let offset = point(px(0.), px(-210.));
            view.presentation.scroll().set_offset(offset);
            view.enter_full_page(super::super::preview::ProjectOrigin::Catalog, cx);
            assert!(view.page_numbers().is_none());
            view.presentation
                .project_scroll
                .set_offset(point(px(0.), px(-320.)));
            view.leave_full_page(false, window, cx);
            assert_eq!(view.page_numbers(), Some((6, 12)));
            assert_eq!(view.presentation.scroll().offset(), offset);
            view.go_to_page(6, window, cx);
            assert_eq!(view.presentation.scroll().offset(), offset);
            view.go_to_page(7, window, cx);
            assert_eq!(view.presentation.scroll().offset().y, px(0.));
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn page_cancel_crossfades_in_place_in_both_directions() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|_, cx| discover.update(cx, populate));
    let frame = |window: &mut VisualTestContext| {
        window.update(|window, cx| window.draw(cx).clear(cx));
        (
            window.debug_bounds("pager-forward"),
            window.debug_bounds("pager-stop"),
        )
    };
    let start = frame(&mut window).0.unwrap();
    let half = axlauncher_ui::motion::SWAP_DURATION / 2;
    for turn in [PageTurn::Loading(5), PageTurn::Idle] {
        let loading = turn.loading().is_some();
        discover.update(&mut window, |view, cx| {
            view.page_turn = turn;
            cx.notify();
        });
        frame(&mut window);
        app.executor().advance_clock(half);
        let (arrow, stop) = frame(&mut window);
        assert_eq!(arrow, stop);
        assert!(arrow.is_some());
        app.executor().advance_clock(half);
        let (arrow, stop) = frame(&mut window);
        assert_eq!(arrow.is_some(), !loading);
        assert_eq!(stop.is_some(), loading);
        assert_eq!(arrow.or(stop).unwrap().size, start.size);
    }
    app.quit();
    Ok(())
}
