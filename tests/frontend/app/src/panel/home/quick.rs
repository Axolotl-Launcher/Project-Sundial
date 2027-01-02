// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use axlauncher_core::desktop::{
    bootstrap::load_startup_with_events, events::DesktopLifecycle, launching::quick::Destination,
    settings::SettingsRequest,
};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath, ManagedFile};
use axlauncher_ui::{
    AppContext, ElementId, Entity, Palette, WindowExt, WindowOptions, accessibility_snapshots, kit,
};
use gpui::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext, Window};

use super::*;

fn with_home(data: DataDir, check: impl FnOnce(&mut VisualTestContext, Entity<RootView>)) {
    let data = data.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data)).unwrap();
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })
    .unwrap();
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(1050.)));
    super::super::tests::wait_for_accounts(&app, &view);
    test.update(|w, cx| w.draw(cx).clear(cx));
    check(&mut test, view);
    app.quit();
}

fn village(root: &Path, last: i64) {
    let save = root.join("saves/Village");
    fs::create_dir_all(&save).unwrap();
    let mut level = b"\x0a\x00\x00\x0a\x00\x04Data\x04\x00\x0aLastPlayed".to_vec();
    level.extend((last * 1000).to_be_bytes());
    level.extend([0, 0]);
    fs::write(save.join("level.dat"), level).unwrap();
}

fn world_action_button(
    window: &Window,
    id: &ElementId,
    action: &'static str,
) -> Option<(Bounds<Pixels>, Option<bool>)> {
    accessibility_snapshots(window)
        .into_iter()
        .find(|n| {
            n.visible()
                && n.path().last() == Some(&ElementId::from(action))
                && n.path().contains(id)
        })
        .map(|n| (n.bounds(), n.disabled()))
}

fn click_world(
    test: &mut VisualTestContext,
    view: &Entity<RootView>,
    owner: &Path,
    action: &'static str,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(test, |root, cx| {
        root.accounts.read(cx).account_selection_pending()
    }) {
        assert!(
            Instant::now() < deadline,
            "initial account read did not finish"
        );
        test.run_until_parked();
        std::thread::yield_now();
    }
    test.update(|window, cx| window.draw(cx).clear(cx));
    let target = Destination::world("Village").unwrap();
    let id = ElementId::Name(format!("quick-{}-{:?}", owner.display(), target.arguments()).into());
    let row = test.debug_bounds("home-quick-content").unwrap();
    let hover = row.origin + gpui::point(px(50.), px(30.));
    test.simulate_mouse_move(hover, None, Modifiers::default());
    test.run_until_parked();
    let deadline = Instant::now() + Duration::from_secs(5);
    let button = loop {
        let button = test.update(|window, cx| {
            window.draw(cx).clear(cx);
            world_action_button(window, &id, action)
        });
        if let Some((bounds, disabled)) = button
            && disabled != Some(true)
        {
            break bounds;
        }
        assert!(Instant::now() < deadline, "quick action never enabled");
        std::thread::sleep(Duration::from_millis(10));
        test.run_until_parked();
    };
    test.simulate_mouse_move(button.center(), None, Modifiers::default());
    test.run_until_parked();
    test.update(|window, cx| window.draw(cx).clear(cx));
    test.simulate_click(button.center(), Modifiers::default());
    test.run_until_parked();
}

#[test]
fn worlds_are_the_default_and_follow_the_selected_instance() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "First", Game::new("1.21.1")).unwrap();
    let second = profile::create(profiles, "Second", Game::new("1.21.4")).unwrap();
    village(&first, 100);
    village(&second, 200);
    with_home(data, |test, view| {
        view.update(test, |root, cx| {
            root.select_instance(first.clone(), cx);
            assert!(!root.home.inventories.loading());
            assert!(matches!(root.entries().as_slice(), [Entry::World(owner, _)] if owner.name() == "First"));
            root.select_instance(second.clone(), cx);
            assert!(matches!(root.entries().as_slice(), [Entry::World(owner, _)] if owner.name() == "Second"));
        });
        test.run_until_parked();
        click_world(test, &view, &second, "quick-play");
        assert!(view.read_with(test, |root, _| root.instances.is_selected(&second)));
        assert!(view.read_with(test, |root, cx| {
            root.accounts.read(cx).dialog_step().is_some()
        }));
    });
}

#[test]
fn quick_controls_follow_the_available_worlds() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    let empty = profile::create(profiles, "Empty", Game::new("1.21.1")).unwrap();
    let saved = profile::create(profiles, "Saved", Game::new("1.21.4")).unwrap();
    village(&saved, 200);
    with_home(data, |test, view| {
        let mut show = |directory| {
            view.update(test, |root, cx| root.select_instance(directory, cx));
            test.run_until_parked();
            test.update(|w, cx| w.draw(cx).clear(cx));
            (
                test.debug_bounds("home-tabs-track"),
                test.debug_bounds("quick-all"),
            )
        };
        assert_eq!(show(empty), (None, None));
        let (tabs, all) = show(saved);
        let tabs = tabs.unwrap();
        assert_eq!(
            tabs.left(),
            test.debug_bounds("home-quick-content").unwrap().left()
        );
        assert_eq!(tabs.size.height, px(36.));
        assert!(all.is_none());
    });
}

fn all_dialog_has_world(window: &Window, owner: &Path, world: &str) -> bool {
    let dialog = ElementId::NamedInteger("dialog-instance".into(), 0);
    let row = ElementId::Name(
        format!(
            "quick-{}-{:?}",
            owner.display(),
            Destination::world(world).unwrap().arguments()
        )
        .into(),
    );
    accessibility_snapshots(window).iter().any(|node| {
        node.path().last() == Some(&ElementId::from("quick-play"))
            && node.path().contains(&row)
            && node.path().contains(&dialog)
    })
}

fn assert_all_dialog_worlds(window: &Window, owner: &Path, worlds: &[&str]) {
    for world in worlds {
        assert!(
            all_dialog_has_world(window, owner, world),
            "all-worlds dialog is missing {world}"
        );
    }
}

#[test]
fn quick_all_dialog_builds_after_the_listener_lease_is_released() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    let dir = profile::create(profiles, "First", Game::new("1.21.1")).unwrap();
    let worlds = [
        "Village", "Desert", "Forest", "Taiga", "Swamp", "Mesa", "Tundra",
    ];
    village(&dir, 100);
    for world in &worlds[1..] {
        let save = dir.join("saves").join(world);
        fs::create_dir_all(&save).unwrap();
        fs::copy(dir.join("saves/Village/level.dat"), save.join("level.dat")).unwrap();
    }
    with_home(data, |test, _| {
        test.run_until_parked();
        test.update(|window, cx| window.draw(cx).clear(cx));
        let all = test.debug_bounds("quick-all").expect("quick-all button");
        test.simulate_click(all.center(), Modifiers::default());
        test.run_until_parked();
        test.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(window.has_active_dialog(cx));
            assert_all_dialog_worlds(window, &dir, &worlds);
        });
    });
}

#[test]
fn server_history_alone_does_not_add_an_unsaved_server() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    for (name, end, address) in [("First", 100, "HOST.test"), ("Second", 300, "host.test")] {
        let dir =
            profile::create(data.path(DataPath::Profiles), name, Game::new("1.21.1")).unwrap();
        let id = dir.file_name().unwrap().to_str().unwrap();
        profile::record_playtime(&dir, id, end, 10, Some(address)).unwrap();
    }
    with_home(data, |test, view| {
        view.update(test, |root, _| {
            root.home.quick.tab = Tab::Servers;
            assert!(root.entries().is_empty());
        });
    });
}

fn shared_versions(data: &DataDir, root: &Path) {
    for name in ["1.21.1", "1.21.4"] {
        let dir = root.join("versions").join(name);
        let settings = ManagedFile::MinecraftInstanceSettings.path(&dir);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            dir.join(format!("{name}.json")),
            format!(r#"{{"id":"{name}","clientVersion":"{name}"}}"#),
        )
        .unwrap();
        fs::write(settings, br#"{"schema_version":1,"isolated":false}"#).unwrap();
    }
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (_, client) = load_startup_with_events(data.clone(), &lifecycle.events());
    futures::executor::block_on(
        client
            .unwrap()
            .submit(SettingsRequest::AddMinecraftRoot(root.to_owned())),
    )
    .unwrap()
    .unwrap();
}

#[test]
fn shared_saves_appear_once_and_offer_only_versions_using_that_directory() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path().join("data")).unwrap();
    profile::create(data.path(DataPath::Profiles), "Other", Game::new("1.21.1")).unwrap();
    let root = tmp.path().join("minecraft");
    shared_versions(&data, &root);
    village(&root, 500);
    with_home(data, |test, view| {
        let owner = view.update(test, |panel, cx| {
            let directory = panel
                .instances
                .entries()
                .find(|entry| entry.name() == "1.21.1")
                .unwrap()
                .location()
                .directory()
                .to_owned();
            panel.select_instance(directory.clone(), cx);
            directory
        });
        test.run_until_parked();
        assert_eq!(view.read_with(test, |panel, _| panel.entries().len()), 1);
        click_world(test, &view, &owner, "choose-world-instance");
        let row = version_item(test);
        test.simulate_mouse_move(row.center(), None, Modifiers::default());
        test.run_until_parked();
        let row = version_item(test);
        test.simulate_click(row.center(), Modifiers::default());
        test.run_until_parked();
        view.read_with(test, |panel, _| {
            assert_eq!(panel.instances.selected().unwrap().name(), "1.21.4");
        });
    });
}

fn enabled_version_bounds(window: &Window) -> Option<Bounds<Pixels>> {
    let nodes = accessibility_snapshots(window);
    let mut labels = nodes
        .iter()
        .filter(|n| n.role() == Some(axlauncher_ui::Role::MenuItem))
        .filter_map(|n| n.label())
        .collect::<Vec<_>>();
    labels.sort_unstable();
    assert_eq!(labels, ["1.21.1", "1.21.4"]);
    nodes
        .iter()
        .find(|n| {
            n.role() == Some(axlauncher_ui::Role::MenuItem)
                && n.label() == Some("1.21.4")
                && n.disabled() != Some(true)
        })
        .map(|n| n.bounds())
}

fn version_item(test: &mut VisualTestContext) -> Bounds<Pixels> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let item = test.update(|w, cx| {
            w.draw(cx).clear(cx);
            enabled_version_bounds(w)
        });
        if let Some(bounds) = item {
            return bounds;
        }
        assert!(Instant::now() < deadline, "version item never enabled");
        std::thread::sleep(Duration::from_millis(10));
        test.run_until_parked();
    }
}

#[test]
fn returning_home_shows_a_new_save_even_with_a_fresh_inventory() {
    use crate::panel::shell::Page;

    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    let dir = profile::create(data.path(DataPath::Profiles), "Game", Game::new("1.21.1")).unwrap();
    with_home(data, |test, view| {
        view.read_with(test, |v, _| {
            assert!(v.selected_inventory().unwrap().worlds.is_empty())
        });
        go(test, &view, Page::Instances);
        village(&dir, 500);
        go(test, &view, Page::Home);
        view.read_with(test, |v, _| {
            assert!(matches!(v.entries().first(), Some(Entry::World(_, w)) if w.name == "Village"));
        });
    });
}

fn go(test: &mut VisualTestContext, view: &Entity<RootView>, page: crate::panel::shell::Page) {
    test.update(|window, cx| view.update(cx, |root, cx| root.select_page(page, window, cx)));
    test.run_until_parked();
}

#[test]
fn switching_instances_resets_the_world_list_position() {
    let tmp = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    for name in ["One", "Two"] {
        let dir = profile::create(profiles, name, Game::new("1.21.1")).unwrap();
        village(&dir, 100);
        for world in ["Bay", "Mountain", "Forest", "River"] {
            let save = dir.join("saves").join(world);
            fs::create_dir_all(&save).unwrap();
            fs::copy(dir.join("saves/Village/level.dat"), save.join("level.dat")).unwrap();
        }
    }
    with_home(data, |test, view| {
        test.simulate_resize(axlauncher_ui::size(px(1100.), px(650.)));
        test.run_until_parked();
        test.update(|w, cx| w.draw(cx).clear(cx));
        let max = view.read_with(test, |root, _| root.home.quick.scroll.max_offset().y);
        assert!(max > px(0.), "the world list should overflow: {max:?}");
        let offset = gpui::point(px(0.), -max);
        view.update(test, |root, _| root.home.quick.scroll.set_offset(offset));
        test.update(|w, cx| w.draw(cx).clear(cx));
        let target = view.read_with(test, |root, _| {
            root.instances
                .entries()
                .map(|instance| instance.location().directory().to_path_buf())
                .find(|directory| !root.instances.is_selected(directory))
                .unwrap()
        });
        view.update(test, |root, cx| root.select_instance(target, cx));
        test.run_until_parked();
        test.update(|w, cx| w.draw(cx).clear(cx));
        assert_eq!(
            view.read_with(test, |root, _| root.home.quick.scroll.offset().y),
            px(0.)
        );
    });
}
