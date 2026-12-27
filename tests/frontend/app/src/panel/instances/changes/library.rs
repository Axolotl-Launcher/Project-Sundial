// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn entering_instances_and_reactivating_the_window_discover_external_profiles() {
    use crate::panel::shell::Page;

    let fixture = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(fixture.path()).unwrap();
    let profiles = data.path(DataPath::Profiles).to_path_buf();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let cx = TestAppContext::single();
    let (window, view) = desktop_window(&cx, data, lifecycle.events());
    let mut visual = VisualTestContext::from_window(window, &cx);
    visual.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let first = profile::create(&profiles, "External", Game::new("1.20.1")).unwrap();
    visual.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert!(view.instances.find(&first).is_none());
            view.navigate(Page::Instances, window, cx);
        });
    });
    wait_for_instance(&cx, &view, &first);
    assert_selection(&cx, &view, Some(&first));
    visual.deactivate_window();
    let second = profile::create(&profiles, "Added while inactive", Game::new("1.20.1")).unwrap();
    visual.update(|window, _| window.activate_window());
    wait_for_instance(&cx, &view, &second);
    assert_selection(&cx, &view, Some(&first));
    drop(view);
    cx.quit();
}

fn wait_for_instance(cx: &TestAppContext, view: &Entity<RootView>, directory: &Path) {
    let deadline = Instant::now() + DEADLINE;
    loop {
        cx.run_until_parked();
        // Discovery starts two artwork queries. A late reply can wake GPUI during quit.
        if cx.read(|cx| {
            let root = view.read(cx);
            root.instances
                .find(directory)
                .is_some_and(|entry| root.artwork_loaded(entry))
        }) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "discovery or artwork did not finish for {directory:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(debug_assertions)]
#[test]
fn external_versions_with_scan_issues_remain_accessible_in_both_library_layouts() {
    use crate::panel::shell::Page;
    use axlauncher_ui::{ElementId, accessibility_snapshots, px, size};
    use gpui::Modifiers;

    let fixture = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(fixture.path().join("launcher")).unwrap();
    create(&data, "Local");
    let root = fixture.path().join(".minecraft");
    for name in ["First", "Second"] {
        let directory = root.join("versions").join(name);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(format!("{name}.json")), b"{").unwrap();
    }
    let lifecycle = DesktopLifecycle::start().unwrap();
    register_minecraft(&data, &lifecycle.events(), root);
    let app = TestAppContext::single();
    app.update(|cx| cx.set_reduce_motion(true));
    let (handle, view) = desktop_window(&app, data, lifecycle.events());
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1280.), px(1000.)));
    window.simulate_accessibility_activation();
    let grouped = window.update(|w, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.instances.issues().count(), 2);
            view.navigate(Page::Instances, w, cx);
        });
        w.draw(cx).clear(cx);
        assert!(w.is_a11y_active());
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.path().last() == Some(&ElementId::from("library.grouped")))
            .unwrap()
            .bounds()
    });
    for name in [
        "instance-tile:Local",
        "instance-tile:First",
        "instance-tile:Second",
    ] {
        assert!(window.debug_bounds(name).is_some());
    }
    window.simulate_click(grouped.center(), Modifiers::default());
    window.update(|w, cx| w.draw(cx).clear(cx));
    let list = window.debug_bounds("instances.view-list").unwrap();
    window.simulate_click(list.center(), Modifiers::default());
    window.update(|w, cx| w.draw(cx).clear(cx));
    let row = window.debug_bounds("instance-row:Second").unwrap();
    window.simulate_click(row.center(), Modifiers::default());
    app.read(|cx| assert_eq!(view.read(cx).instances.selected().unwrap().name(), "Second"));
    app.quit();
}
