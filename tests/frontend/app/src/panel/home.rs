// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn home_spacing_uses_the_width_inside_window_decorations() {
    let mut app = TestAppContext::single();
    let test = app.add_empty_window();
    let handle = test.update(|window, _| window.window_handle());
    test.simulate_resize(axlauncher_ui::size(px(1001.), px(640.)));
    let client = gpui::Decorations::Client {
        tiling: gpui::Tiling::default(),
    };
    test.simulate_window_decorations_change(handle, client);
    let compact = test.update(|window, _| Geometry::new(window));
    assert_eq!(compact.inset, INSET_COMPACT);
    assert_eq!(compact.heading_top(), px(40.));

    test.simulate_window_decorations_change(handle, gpui::Decorations::Server);
    let wide = test.update(|window, _| Geometry::new(window));
    assert_eq!(wide.inset, INSET);
    assert_eq!(wide.heading_top(), px(84.));
    assert!(compact.name < wide.name);
}

#[cfg(debug_assertions)]
pub(in crate::panel) fn home_window(
    app: &TestAppContext,
    startup: crate::Startup,
) -> gpui::Result<(VisualTestContext, gpui::Entity<RootView>)> {
    let (handle, view) = axlauncher_ui::test_window!(app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(startup, window, cx))
        })
    })?;
    wait_for_accounts(app, &view);
    Ok((VisualTestContext::from_window(handle, app), view))
}

#[cfg(debug_assertions)]
fn wait_for_account_button(test: &mut VisualTestContext) -> gpui::Bounds<Pixels> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        test.run_until_parked();
        test.update(|w, cx| w.draw(cx).clear(cx));
        if let Some(bounds) = test.debug_bounds("home-add-account") {
            return bounds;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Missing home-add-account"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(debug_assertions)]
pub(super) fn wait_for_accounts(app: &TestAppContext, view: &axlauncher_ui::Entity<RootView>) {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.run_until_parked();
        if !app.read(|cx| view.read(cx).accounts.read(cx).account_selection_pending()) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "initial account read did not finish"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(debug_assertions)]
#[test]
fn welcome_cover_leads_to_instance_creation_and_discover() -> gpui::Result<()> {
    use crate::panel::shell::Page;
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    for (width, palette) in [(1200., Palette::Dark), (720., Palette::Light)] {
        test.simulate_resize(axlauncher_ui::size(px(width), px(640.)));
        test.update(|_, cx| palette.apply(cx));
        let account = wait_for_account_button(&mut test);
        let cover = test.debug_bounds("home-welcome-cover").unwrap();
        let button = test.debug_bounds("home-empty-primary").unwrap();
        let browse = test.debug_bounds("home-empty-browse").unwrap();
        assert_eq!(button.size.height, px(44.));
        assert_eq!(
            account.center().y,
            browse.center().y,
            "{width}: {account:?} {browse:?} {button:?}"
        );
        assert_eq!(account.size.height, px(56.));
        assert!(account.right() < browse.left());
        assert!(browse.left() >= cover.left() && browse.right() < button.left());
        assert_eq!(browse.top(), button.top());
        assert_eq!(browse.size.height, button.size.height);
        assert!(button.left() > cover.center().x && button.top() > cover.center().y);
        assert!(button.right() <= cover.right() && button.bottom() <= cover.bottom());
        assert!(test.debug_bounds("home-play").is_none());
    }
    let action = test.debug_bounds("home-empty-primary").unwrap();
    test.simulate_click(action.center(), gpui::Modifiers::default());
    test.run_until_parked();
    app.read(|cx| assert!(matches!(view.read(cx).page, Page::NewInstance(_))));
    let home = test.debug_bounds("navigate-home").unwrap();
    test.simulate_click(home.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    let browse = test.debug_bounds("home-empty-browse").unwrap();
    test.simulate_click(browse.center(), gpui::Modifiers::default());
    app.read(|cx| assert_eq!(view.read(cx).page, Page::Discover));
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn home_has_one_switcher_and_no_sidebar_downloads() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let day = stats::calendar::tests::seed_calendar(&data);
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    view.update(&mut test, |root, cx| {
        root.home.widgets.calendar_day = Some(day);
        root.refresh_home(false, cx);
    });
    test.simulate_resize(axlauncher_ui::size(px(1512.), px(1050.)));
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("account-capsule").is_none());
    let info = test.debug_bounds("home.section.info").unwrap();
    check_hover(&mut test, &app, info);
    test.simulate_click(info.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
        let frame = view.update(cx, |view, cx| view.home.scroll.frame(w, cx));
        assert_eq!(frame.current, Section::Info);
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        assert!(!nodes.iter().any(
            |n| n.path().last() == Some(&axlauncher_ui::ElementId::from("navigate-downloads"))
        ));
    });
    stats::calendar::tests::check_calendar(&mut test, &view);
    check_upward_scroll(&mut test, &app, &view);
    check_feed_scroll(&mut test, &app, &view);
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
fn check_hover(test: &mut VisualTestContext, app: &TestAppContext, info: gpui::Bounds<Pixels>) {
    let bubble = |test: &mut VisualTestContext| {
        let id = axlauncher_ui::ElementId::from("quiet-tooltip-bubble");
        test.update(|w, cx| {
            w.draw(cx).clear(cx);
            axlauncher_ui::accessibility_snapshots(w)
                .into_iter()
                .find(|node| node.path().last() == Some(&id))
                .map(|node| node.bounds())
        })
    };
    assert!(bubble(test).is_none());
    test.simulate_event(gpui::MouseMoveEvent {
        position: info.center(),
        ..Default::default()
    });
    test.run_until_parked();
    app.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    test.run_until_parked();
    let tip = bubble(test).expect("hovering the information shortcut shows its own tooltip");
    assert!(tip.right() <= info.left());
    test.simulate_event(gpui::MouseMoveEvent {
        position: gpui::point(px(500.), px(450.)),
        ..Default::default()
    });
    test.run_until_parked();
    assert!(bubble(test).is_none());
}

#[cfg(debug_assertions)]
fn check_upward_scroll(
    test: &mut VisualTestContext,
    app: &TestAppContext,
    view: &axlauncher_ui::Entity<RootView>,
) {
    let offset = |test: &mut VisualTestContext| {
        test.update(|w, cx| {
            w.simulate_next_frame(cx);
            w.draw(cx).clear(cx);
            view.read(cx).home.scroll.offset()
        })
    };
    let wheel = |test: &mut VisualTestContext, lines| {
        test.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(500.), px(450.)),
            delta: gpui::ScrollDelta::Lines(gpui::point(0., lines)),
            ..Default::default()
        })
    };
    app.update(crate::enable_standard_balanced_motion);
    let start = offset(test);
    wheel(test, 3.);
    assert_eq!(
        offset(test),
        start,
        "native scrolling must not move the page before its first frame"
    );
    app.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    let middle = offset(test);
    assert!(middle < start && middle > px(0.), "{middle:?} vs {start:?}");
    wheel(test, 3.);
    app.executor()
        .advance_clock(std::time::Duration::from_millis(55));
    let next = offset(test);
    assert!(next < middle && next > px(0.));
    wheel(test, -3.);
    app.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    assert!(offset(test) > next);
    app.executor()
        .advance_clock(std::time::Duration::from_millis(380));
    assert_eq!(offset(test), start);
}

#[cfg(debug_assertions)]
fn check_feed_scroll(
    test: &mut VisualTestContext,
    app: &TestAppContext,
    view: &axlauncher_ui::Entity<RootView>,
) {
    use std::time::Duration;
    view.update(test, |root, cx| {
        news::tests::long_feed(root);
        cx.notify();
    });
    let frame = |test: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        test.update(|w, cx| {
            w.simulate_next_frame(cx);
            w.draw(cx).clear(cx);
            view.read(cx).home.scroll.offset()
        })
    };
    let wheel = |test: &mut VisualTestContext, dy| {
        test.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(640.), px(500.)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(dy))),
            ..Default::default()
        })
    };
    let info = frame(test, 0);
    wheel(test, -60.);
    assert_eq!(frame(test, 200), info + px(60.));
    let news = test.debug_bounds("home.section.news").unwrap();
    test.simulate_click(news.center(), gpui::Modifiers::default());
    let top = frame(test, 400);
    assert!(top > info);
    wheel(test, -240.);
    let halfway = frame(test, 45);
    assert!(halfway > top && halfway < top + px(240.));
    let down = frame(test, 200);
    assert_eq!(down, top + px(240.));
    wheel(test, 300.);
    let back = frame(test, 60);
    assert!(back < down && back > top);
    assert_eq!(frame(test, 180), top - px(60.));
    wheel(test, -100.);
    assert_eq!(frame(test, 200), top + px(40.));
    wheel(test, 40.);
    assert_eq!(frame(test, 200), top);
    wheel(test, 60.);
    assert_eq!(frame(test, 200), top - px(60.));
}

#[cfg(debug_assertions)]
#[test]
fn only_the_arrow_opens_the_home_instance_menu() -> gpui::Result<()> {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "First", Game::new("1.21.1"))?;
    let second = profile::create(profiles, "Second", Game::new("1.20.4"))?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(850.)));
    view.update(&mut test, |root, cx| {
        use crate::panel::instances::InstanceOperation;
        root.select_instance(first.clone(), cx);
        root.instance_operations
            .begin(first.clone(), InstanceOperation::Install);
        let selected = root.instances.selected().unwrap();
        assert_eq!(root.home_phase(selected, cx), launch::Phase::Installing);
        assert!(root.instance_files_busy(&first));
        assert!(!root.instance_files_busy(&second));
        root.instance_operations
            .finish(&first, InstanceOperation::Install);
        assert!(!root.instance_files_busy(&first));
    });
    let account = wait_for_account_button(&mut test);
    let picker = test.debug_bounds("home-instance-picker").unwrap();
    assert!(test.debug_bounds("home-tabs-track").is_none());
    let arrow = test.debug_bounds("home-instance-arrow").unwrap();
    let name = test.debug_bounds("home-instance-name").unwrap();
    assert!(arrow.size.width >= px(44.));
    assert!(name.right() < picker.left());
    assert!(picker.contains(&arrow.center()));
    let play = test.debug_bounds("home-play").unwrap();
    let content = test.debug_bounds("home-instance-content").unwrap();
    let more = test.debug_bounds("home-instance-more").unwrap();
    assert_eq!(play.size.height, px(48.));
    assert_eq!(more.size, axlauncher_ui::size(px(48.), px(48.)));
    assert_eq!(more.top(), play.top());
    assert_eq!(more.left() - content.right(), px(12.));
    assert_eq!(play.left() - more.right(), px(12.));
    assert_eq!(account.size.height, px(56.));
    assert_eq!(content.size.height, play.size.height);
    assert_eq!(content.top(), play.top());
    assert!(
        (account.center().y - play.center().y).abs() <= px(1.),
        "Home dock wrapped: {account:?}, {content:?}, {play:?}"
    );
    for (trigger, label, path) in [
        ("home-instance-arrow", "Second", second),
        ("home-instance-arrow", "First", first),
    ] {
        switch_via_picker(&mut test, &view, trigger, label, &path);
    }
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
fn switch_via_picker(
    test: &mut VisualTestContext,
    view: &gpui::Entity<RootView>,
    trigger: &'static str,
    label: &str,
    path: &std::path::Path,
) {
    let hit = test.debug_bounds(trigger).unwrap();
    test.simulate_click(hit.center(), gpui::Modifiers::default());
    test.run_until_parked();
    let row = menu_item_bounds(test, label);
    test.simulate_click(row.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(view.read(cx).page, crate::panel::shell::Page::Home);
        assert!(view.read(cx).instances.is_selected(path));
    });
}

#[cfg(debug_assertions)]
fn menu_item_bounds(test: &mut VisualTestContext, label: &str) -> gpui::Bounds<Pixels> {
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        nodes
            .into_iter()
            .find(|n| n.role() == Some(axlauncher_ui::Role::MenuItem) && n.label() == Some(label))
            .unwrap()
            .bounds()
    })
}
