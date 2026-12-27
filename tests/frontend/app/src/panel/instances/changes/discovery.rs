// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::shell::Page;

#[test]
fn entering_instances_and_reactivating_the_window_discover_external_profiles() {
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
                .is_some_and(|entry| root.instance_art_ready(entry))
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
