// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

#[cfg(debug_assertions)]
pub(super) fn wait_for_accounts(app: &TestAppContext, view: &axlauncher_ui::Entity<RootView>) {
    use std::time::{Duration, Instant};

    // The runtime reads accounts asynchronously after GPUI parks. Until that
    // read finishes, Home's launch button animates its busy state and quick
    // play stays disabled, so wait before interacting or measuring idle frames.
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
fn home_has_one_switcher_and_no_sidebar_downloads() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1512.), px(1050.)));
    wait_for_accounts(&app, &view);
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
    app.update(|cx| cx.set_reduce_motion(false));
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
fn overflowing_recent_rows_own_the_wheel_until_the_list_fits() -> gpui::Result<()> {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let profiles = data.path(DataPath::Profiles);
    for name in ["One", "Two", "Three", "Four", "Five"] {
        profile::create(profiles, name, Game::new("1.21.1"))?;
    }
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    let draw = |test: &mut VisualTestContext| {
        test.run_until_parked();
        test.update(|w, cx| w.draw(cx).clear(cx));
    };
    test.simulate_resize(axlauncher_ui::size(px(720.), px(560.)));
    wait_for_accounts(&app, &view);
    draw(&mut test);
    let rows = test.debug_bounds("home-recent-content").unwrap();
    let position = rows.origin + gpui::point(px(50.), px(30.));
    for delta in [
        gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
        gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-500.))),
        gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
    ] {
        test.simulate_event(gpui::ScrollEvent {
            position,
            delta,
            ..Default::default()
        });
        draw(&mut test);
        assert_eq!(view.read_with(&test, |v, _| v.home.scroll.offset()), px(0.));
        assert!(test.debug_bounds("home-recent-content").unwrap().top() < rows.top());
    }
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(1050.)));
    draw(&mut test);
    let position = test.debug_bounds("home-recent-content").unwrap().center();
    test.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
        ..Default::default()
    });
    draw(&mut test);
    assert!(view.read_with(&test, |v, _| v.home.scroll.offset()) > px(0.));
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn name_and_arrow_switch_instances_without_leaving_home() -> gpui::Result<()> {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "First", Game::new("1.21.1"))?;
    let second = profile::create(profiles, "Second", Game::new("1.20.4"))?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(850.)));
    wait_for_accounts(&app, &view);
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
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("home-instance-arrow").unwrap().size.width >= px(44.));
    for (trigger, label, path) in [
        ("home-instance-name", "Second", second),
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
