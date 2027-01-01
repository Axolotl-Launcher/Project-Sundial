// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::{home_window, wait_for_accounts};
use super::*;
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use gpui::{Modifiers, MouseMoveEvent, TestAppContext, VisualTestContext, point, size};

#[test]
fn first_profile_and_last_removal_swap_the_home_surface_in_place() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let startup = crate::Startup::from_snapshot(snapshot);
    let instances =
        axlauncher_core::desktop::instances::DesktopInstances::new(data.clone(), &startup.events);
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, startup)?;
    test.simulate_resize(size(px(1250.), px(850.)));
    draw(&mut test);
    assert!(test.debug_bounds("home-welcome-cover").is_some());
    assert!(test.debug_bounds("home-instance-picker").is_none());
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "First", Game::new("1.21.1"))?;
    view.update(&mut test, |root, cx| root.check_instance_directories(cx));
    wait_for_count(&view, &mut test, 1);
    assert!(test.debug_bounds("home-welcome-cover").is_none());
    assert!(test.debug_bounds("home-instance-cover").is_some());
    assert!(view.read_with(&test, |root, _| root.instances.is_selected(&first)));
    let name = test.debug_bounds("home-instance-name").unwrap().center();
    move_to(&mut test, name);
    assert!(test.debug_bounds("home-quick-content").is_none());
    let second = profile::create(profiles, "Second", Game::new("1.21.1"))?;
    view.update(&mut test, |root, cx| root.check_instance_directories(cx));
    wait_for_count(&view, &mut test, 2);
    dwell(&app, &mut test, name + point(px(1.), px(0.)));
    wheel(&mut test, name, -3.);
    assert!(view.read_with(&test, |root, _| root.instances.is_selected(&second)));
    for (directory, count) in [(&second, 1), (&first, 0)] {
        instances
            .delete(directory, directory.file_name().unwrap().to_str().unwrap())
            .unwrap();
        wait_for_count(&view, &mut test, count);
        assert!(test.debug_bounds("home-title-row--1").is_none());
        assert!(test.debug_bounds("home-quick-content").is_none());
    }
    assert!(test.debug_bounds("home-welcome-cover").is_some());
    assert!(test.debug_bounds("home-empty-browse").is_some());
    assert!(test.debug_bounds("home-instance-cover").is_none());
    assert!(test.debug_bounds("home-play").is_none());
    app.quit();
    Ok(())
}

fn wait_for_count(view: &gpui::Entity<RootView>, test: &mut VisualTestContext, count: usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        test.run_until_parked();
        let actual = view.read_with(test, |root, _| root.instances.entries().count());
        if actual == count {
            test.update(|window, cx| window.draw(cx).clear(cx));
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Expected {count} profiles, found {actual}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn switching_from_short_to_long_uses_the_full_heading_width() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    for name in ["Alpha", "Better MC [FABRIC] - BMC2 Edition"] {
        profile::create(data.path(DataPath::Profiles), name, Game::new("1.21.1"))?;
    }
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    wait_for_accounts(&app, &view);
    app.update(crate::enable_standard_balanced_motion);
    test.simulate_resize(size(px(1920.), px(940.)));
    draw(&mut test);
    let short = test.debug_bounds("home-instance-name").unwrap();
    move_to(&mut test, short.center());
    advance_frame(&app, &mut test, 99);
    assert!(!view.read_with(&test, |root, _| root.home.titles.open));
    move_to(&mut test, point(px(10.), px(10.)));
    advance_frame(&app, &mut test, 101);
    assert!(!view.read_with(&test, |root, _| root.home.titles.open));
    dwell(&app, &mut test, short.center());
    assert!(view.read_with(&test, |root, _| root.home.titles.open));
    advance_frame(&app, &mut test, 600);
    wheel(&mut test, short.center(), -3.);
    for ms in [60, 100, 440] {
        advance_frame(&app, &mut test, ms);
        let column = test.debug_bounds("home-title-column").unwrap();
        let selected = test.debug_bounds("home-title-row-0").unwrap();
        let heading = test.debug_bounds("home-instance-name").unwrap();
        assert!(column.right() >= heading.right() - px(2.));
        assert!(selected.right() >= heading.right() - px(2.));
    }
    move_to(&mut test, point(px(10.), px(10.)));
    advance_frame(&app, &mut test, 600);
    let long = test.debug_bounds("home-instance-name").unwrap();
    assert!(long.size.width > px(56. * 12.));
    test.simulate_resize(size(px(720.), px(740.)));
    draw(&mut test);
    let narrow = test.debug_bounds("home-instance-name").unwrap();
    let arrow = test.debug_bounds("home-instance-arrow").unwrap();
    assert!(narrow.right() < arrow.left() && arrow.right() <= px(720.));
    app.quit();
    Ok(())
}

#[test]
fn title_hit_area_stays_in_the_column_and_releases_the_background() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    create_instances(&data)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    test.simulate_resize(size(px(1080.), px(940.)));
    draw(&mut test);
    let name = test.debug_bounds("home-instance-name").unwrap();
    dwell(&app, &mut test, name.center());
    let area = test.debug_bounds("home-title-column").unwrap();
    let row = test.debug_bounds("home-title-row-1").unwrap();
    assert!(
        (area.left() - name.left() + px(16.)).abs() < px(2.),
        "{area:?} {name:?}"
    );
    assert!(area.right() > name.right() && area.right() < px(1080.));
    let x = name.center().x;
    let y = row.center().y;
    wheel(&mut test, name.center(), -3.);
    let previous = test.debug_bounds("home-title-row--1").unwrap();
    assert_eq!(previous.size.height, row.size.height);
    assert!((name.center().y - previous.center().y - (y - name.center().y)).abs() < px(2.));
    let above = point(x, previous.center().y);
    let expanded = test.debug_bounds("home-title-column").unwrap();
    assert!(expanded.contains(&above));
    move_to(&mut test, above);
    wheel(&mut test, above, 3.);
    view.read_with(&test, |root, _| {
        assert_eq!(root.instances.selected().unwrap().name(), "Alpha");
    });
    assert!(test.debug_bounds("home-title-row-0").is_none());
    confirm_title(&app, &mut test, name.center());
    for outside in [
        point(area.right() + px(4.), y),
        point(area.left() - px(4.), y),
        point(x, area.top() - px(4.)),
        point(x, area.bottom() + px(4.)),
    ] {
        dwell(&app, &mut test, name.center());
        move_to(&mut test, area.bottom_right() - point(px(4.), px(4.)));
        assert!(test.debug_bounds("home-title-row-1").is_some());
        move_to(&mut test, outside);
        assert!(test.debug_bounds("home-title-row-1").is_none());
    }
    dwell(&app, &mut test, name.center());
    let outside = point(area.right() + px(4.), y);
    wheel(&mut test, outside, -3.);
    view.read_with(&test, |root, _| {
        assert_eq!(root.instances.selected().unwrap().name(), "Alpha");
        assert!(root.home.scroll.offset() > px(0.));
    });
    app.quit();
    Ok(())
}

#[test]
fn hovering_the_name_gives_the_column_the_wheel_and_keeps_the_choice_on_exit() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    create_instances(&data)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let selected = || {
        app.read(|cx| {
            let root = view.read(cx);
            assert_eq!(root.home.scroll.offset(), px(0.));
            root.instances.selected().unwrap().name().to_owned()
        })
    };
    for width in [720., 1250.] {
        test.simulate_resize(size(px(width), px(740.)));
        draw(&mut test);
        assert!(test.debug_bounds("home-title-row-0").is_none());
        let name = test.debug_bounds("home-instance-name").unwrap();
        dwell(&app, &mut test, name.center());
        assert!(test.debug_bounds("home-quick-content").is_none());
        let row = test.debug_bounds("home-title-row-1").unwrap();
        assert!(row.top() >= name.bottom() && row.right() < px(width));
        assert!(
            (row.left() - name.left()).abs() < px(3.),
            "{row:?} {name:?}"
        );
        wheel(&mut test, name.center(), 3.);
        assert_eq!(selected(), "Alpha");
        wheel(&mut test, name.center(), -3.);
        assert!(selected().starts_with("Bravo"));
        wheel(&mut test, name.center(), 3.);
        assert_eq!(selected(), "Alpha");
        select_last(&mut test, name.center(), selected);
        move_to(&mut test, point(px(10.), px(10.)));
        assert!(test.debug_bounds("home-title-row-1").is_none());
        assert!(test.debug_bounds("home-title-row-0").is_none());
        assert_eq!(selected(), "Delta");
        dwell(&app, &mut test, name.center());
        wheel(&mut test, name.center(), -3.);
        assert_eq!(selected(), "Delta");
        assert!(test.debug_bounds("home-title-row-1").is_none());
        let previous = test.debug_bounds("home-title-row--1").unwrap();
        test.simulate_click(previous.center(), Modifiers::default());
        draw(&mut test);
        assert_eq!(selected(), "Charlie");
        dwell(&app, &mut test, name.center());
        wheel(&mut test, name.center(), 3.);
        assert!(selected().starts_with("Bravo"));
        wheel(&mut test, name.center(), 3.);
        assert_eq!(selected(), "Alpha");
        move_to(&mut test, point(px(10.), px(10.)));
    }
    check_motion(&app, &mut test, &view);
    app.quit();
    Ok(())
}

fn dwell(app: &TestAppContext, test: &mut VisualTestContext, name: gpui::Point<Pixels>) {
    move_to(test, name);
    advance_frame(app, test, 100);
}

fn confirm_title(app: &TestAppContext, test: &mut VisualTestContext, name: gpui::Point<Pixels>) {
    dwell(app, test, name);
    assert!(test.debug_bounds("home-title-row-0").is_some());
    test.simulate_click(name, Modifiers::default());
    draw(test);
    dwell(app, test, name + point(px(1.), px(0.)));
    assert!(test.debug_bounds("home-title-row-0").is_none());
    move_to(test, point(px(10.), px(10.)));
}

fn select_last(
    test: &mut VisualTestContext,
    name: gpui::Point<Pixels>,
    selected: impl Fn() -> String,
) {
    let last = test.debug_bounds("home-title-row-3").unwrap();
    let area = test.debug_bounds(TAIL_GROUP).unwrap();
    assert!(!area.contains(&name));
    move_to(test, last.center());
    test.simulate_click(last.center(), Modifiers::default());
    draw(test);
    assert_eq!(selected(), "Delta");
    assert!(test.debug_bounds("home-title-row-0").is_none());
    move_to(test, last.center() + point(px(1.), px(1.)));
    assert!(test.debug_bounds("home-title-row--1").is_none());
    assert_eq!(selected(), "Delta");
}

fn create_instances(data: &DataDir) -> gpui::Result<()> {
    let profiles = data.path(DataPath::Profiles);
    for name in [
        "Alpha",
        "Bravo with a long name that extends beyond the window",
        "Charlie",
        "Delta",
    ] {
        profile::create(profiles, name, Game::new("1.21.1"))?;
    }
    Ok(())
}

fn advance_frame(app: &TestAppContext, test: &mut VisualTestContext, ms: u64) {
    app.executor().advance_clock(Duration::from_millis(ms));
    test.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
    });
}

fn check_motion(app: &TestAppContext, test: &mut VisualTestContext, view: &gpui::Entity<RootView>) {
    app.update(crate::enable_standard_balanced_motion);
    let name = test.debug_bounds("home-instance-name").unwrap().center();
    dwell(app, test, name);
    let frame = |test: &mut VisualTestContext, ms| advance_frame(app, test, ms);
    frame(test, 60);
    assert!(test.debug_bounds("home-title-sharp-Alpha").is_some());
    assert!(test.debug_bounds("home-title-row-2").is_some());
    assert!(test.debug_bounds("home-title-sharp-Charlie").is_none());
    frame(test, 540);
    assert!(test.debug_bounds("home-title-sharp-Charlie").is_some());
    assert!(test.debug_bounds("home-quick-content").is_none());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !view.read_with(test, |root, _| {
        root.instances
            .entries()
            .take(2)
            .all(|entry| root.instance_art_ready(entry))
    }) {
        assert!(std::time::Instant::now() < deadline, "Artwork did not load");
        std::thread::sleep(Duration::from_millis(10));
        draw(test);
    }
    let before = test.debug_bounds("home-title-row-1").unwrap();
    wheel(test, name, -3.);
    frame(test, 60);
    let moving = test.debug_bounds("home-title-row--1").unwrap();
    assert!(moving.center().y < name.y && moving.center().y > name.y - before.size.height);
    assert!(view.read_with(test, |root, _| root.home.titles.previous.is_some()));
    wheel(test, name, 3.);
    frame(test, 250);
    assert!(view.read_with(test, |root, _| root.home.titles.previous.is_none()));
    frame(test, 520);
    assert_eq!(test.debug_bounds("home-title-row-1").unwrap(), before);
    move_to(test, point(px(10.), px(10.)));
    frame(test, 600);
    assert!(test.debug_bounds("home-title-row-1").is_none());
    assert!(test.debug_bounds("home-title-row-0").is_none());
}

fn draw(test: &mut VisualTestContext) {
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
}

fn move_to(test: &mut VisualTestContext, position: gpui::Point<Pixels>) {
    test.simulate_event(MouseMoveEvent {
        position,
        ..Default::default()
    });
    draw(test);
}

fn wheel(test: &mut VisualTestContext, position: gpui::Point<Pixels>, lines: f32) {
    test.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., lines)),
        ..Default::default()
    });
    draw(test);
}

#[test]
fn the_last_visible_row_depends_on_the_viewport_and_library_end() {
    let end =
        |height, offset| TitleViewport::new(px(height), px(48.), px(60.)).visible_end(offset, 7);
    assert_eq!(end(260., 0.), 4);
    assert_eq!(end(270., 0.), 5);
    assert_eq!(end(270., 1.), 6);
    assert_eq!(end(270., 5.), 7);
}

#[test]
fn the_last_instance_sharpens_as_it_scrolls_out_of_the_bottom_mask() {
    let viewport = TitleViewport::new(px(1200.), px(48.), px(60.));
    assert_eq!(viewport.visible_end(0., 20), 6);
    assert_eq!(viewport.clear_until(), 3.);
    assert_eq!(viewport.fade_at(5.5), 1.);
    assert_eq!(viewport.fade_at(5.), 0.8);
    assert_eq!(viewport.fade_at(4.), 0.4);
    assert_eq!(viewport.fade_at(3.), 0.);
    assert_eq!(viewport.fade_at(0.), 0.);
}

#[test]
fn fine_scroll_accumulates_and_discards_reversed_motion() {
    let mut titles = Titles::default();
    let mut step = |dy| titles.step(ScrollDelta::Pixels(point(px(0.), px(dy))));
    assert_eq!(step(15.), 0);
    assert_eq!(step(-30.), 0);
    assert_eq!(step(-20.), 1);
    assert_eq!(step(48.), -1);
}
