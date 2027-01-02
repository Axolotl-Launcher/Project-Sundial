// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn launching_without_an_account_asks_for_one_without_starting_the_game() {
    use crate::panel::shell::Page;

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "First", Game::new("1.21.11")).unwrap();
    let directory = profile::create(profiles, "Second", Game::new("1.21.11")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let cx = TestAppContext::single();
    cx.update(|cx| cx.set_reduce_motion(true));
    let (window, view) = desktop_window(&cx, data, lifecycle.events());
    let deadline = Instant::now() + DEADLINE;
    while cx.update(|cx| {
        view.update(cx, |view, cx| {
            let entry = view.instances.find(&directory).unwrap();
            view.launch_block(entry, cx).is_some()
        })
    }) {
        assert!(Instant::now() < deadline, "launch button stayed disabled");
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    VisualTestContext::from_window(window, &cx).update(|window, cx| {
        view.update(cx, |view, cx| {
            view.page = Page::Instances;
            view.select_instance(first, cx);
            view.launch(&directory, window, cx);
            assert_eq!(view.page, Page::Instances);
            assert!(view.accounts.read(cx).dialog_step().is_some());
            assert!(view.instances.is_selected(&directory));
            assert!(view.launches.is_empty());
            assert!(view.launch_controls.is_empty());
        });
    });
    cx.quit();
}

#[test]
fn an_unavailable_game_tree_releases_the_launch_after_failure() {
    use crate::launches::Launch;
    use axlauncher_storage::{GameAccess, GameDir, GameLayout, VersionPath};

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let root = temp.path().join("native");
    std::fs::create_dir(&root).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let settings = register_minecraft(&data, &lifecycle.events(), root);
    let tree = GameDir::new(
        settings.minecraft_roots().next().unwrap().path(),
        GameLayout::Minecraft {
            launcher_cache: data.path(DataPath::Cache).to_owned(),
        },
    );
    let document = tree.version_path("fixture", VersionPath::Document);
    let directory = document.parent().unwrap();
    std::fs::create_dir_all(directory).unwrap();
    std::fs::write(&document, br#"{"id":"fixture","clientVersion":"1.21.11"}"#).unwrap();
    let _lock = tree.lock(GameAccess::Install).unwrap();
    let cx = TestAppContext::single();
    let (window, view) = desktop_window(&cx, data, lifecycle.events());
    VisualTestContext::from_window(window, &cx).update(|window, cx| {
        view.update(cx, |view, cx| {
            let entry = view.instances.find(directory).unwrap();
            let job = view.launch_job(entry, "Fixture".into()).unwrap();
            let player = axlauncher_core::desktop::launching::Player::offline("Fixture");
            view.start_launch(directory, job, player, window, cx);
        });
    });
    cx.read(|cx| assert!(view.read(cx).launches.contains_key(directory)));
    let deadline = Instant::now() + DEADLINE;
    loop {
        cx.run_until_parked();
        let settled = cx.read(|cx| {
            matches!(
                view.read(cx)
                    .launches
                    .get(directory)
                    .map(|record| &record.status),
                Some(Launch::Failed(_))
            )
        });
        if settled {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the blocked launch did not settle"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    cx.read(|cx| assert!(!view.read(cx).instance_files_busy(directory)));
    let mut visual = VisualTestContext::from_window(window, &cx);
    visual.update(|window, cx| window.draw(cx).clear(cx));
    assert!(visual.debug_bounds("crash-diagnosis").is_some());
    assert!(visual.debug_bounds("crash-actions").is_some());
    cx.quit();
}
