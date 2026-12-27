// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DesktopLifecycle, Modifiers, VisualTestContext, click, library_window, profile, px, size, tr,
    wait_for, wait_until,
};
use axlauncher_core::desktop::{
    instance_settings::{InstanceTarget, submit_rename},
    settings::{GlobalHeap, MaximumHeap, MemoryAllocation},
};
use axlauncher_ui::{
    ElementId, NotificationType, SharedString, WindowExt, accessibility_snapshots,
};

fn choose(window: &mut VisualTestContext, key: &'static str) {
    window.run_until_parked();
    let center = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.visible() && node.label() == Some(tr(cx, key)))
            .unwrap_or_else(|| panic!("Missing {key}"))
            .bounds()
            .center()
    });
    window.simulate_click(center, Modifiers::default());
}

fn save_enabled(window: &mut VisualTestContext) -> bool {
    button_enabled(window, "save-memory")
}

fn save_finished(window: &mut VisualTestContext) -> bool {
    !save_enabled(window) && window.debug_bounds("cancel-memory").is_none()
}

fn button_enabled(window: &mut VisualTestContext, id: &'static str) -> bool {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        let button = nodes
            .iter()
            .find(|node| node.path().last() == Some(&ElementId::from(id)))
            .unwrap();
        button.disabled() != Some(true)
    })
}

fn selected_directory(view: &super::RootView) -> std::path::PathBuf {
    view.instances
        .selected()
        .unwrap()
        .location()
        .directory()
        .to_owned()
}

fn edit_heap(window: &mut VisualTestContext, digits: &str) {
    choose(window, "settings.memory.editor.input-name");
    window.simulate_keystrokes("secondary-a");
    window.simulate_keystrokes(digits);
    window.run_until_parked();
}

fn visible_text(window: &mut VisualTestContext, text: &str) -> bool {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w).iter().any(|node| {
            node.visible() && (node.label() == Some(text) || node.value() == Some(text))
        })
    })
}

#[test]
fn instance_memory_external_rename_keeps_the_draft_until_discarded() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "navigate-home");
    choose(&mut window, "home.more");
    window.run_until_parked();
    let settings = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.visible()
                    && node.role() == Some(gpui::Role::MenuItem)
                    && node.label() == Some(tr(cx, "navigation.settings"))
            })
            .unwrap()
            .bounds()
    });
    window.simulate_click(settings.center(), Modifiers::default());
    wait_for(&mut window, "save-memory");
    choose(&mut window, "instances.memory.manual");
    edit_heap(&mut window, "1 5 3 6");
    let rename = app.read(|cx| {
        let view = view.read(cx);
        let paths = view.paths.clone().unwrap();
        let target = InstanceTarget::for_root(view.instances.selected().unwrap(), &paths).unwrap();
        submit_rename(
            target.into(),
            paths,
            lifecycle.events(),
            "Renamed".into(),
            Some("Renamed".into()),
        )
    });
    let renamed = futures::executor::block_on(rename).unwrap();
    let keep = app.read(|cx| tr(cx, "instances.memory.keep"));
    wait_until(
        &mut window,
        "discard prompt after folder rename",
        |window| visible_text(window, keep),
    );
    choose(&mut window, "instances.memory.keep");
    window.run_until_parked();
    let changed = app.read(|cx| tr(cx, "instances.memory.instance-changed"));
    assert!(visible_text(&mut window, changed));
    assert!(visible_text(&mut window, "1536"));
    assert!(!visible_text(&mut window, keep));
    assert!(!save_enabled(&mut window));
    click(&mut window, "instance-settings-close");
    choose(&mut window, "instances.memory.discard");
    window.run_until_parked();
    assert!(window.debug_bounds("instance-settings").is_none());
    assert_eq!(profile::read(&renamed).unwrap().unwrap().memory(), None);
    app.quit();
}

#[test]
fn instance_memory_uses_live_global_value_without_replacing_manual_input() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    choose(&mut window, "instances.memory.manual");
    edit_heap(&mut window, "1 5 3 6");
    let client = app.read(|cx| view.read(cx).settings_client.clone().unwrap());
    let (reply, _cancel) =
        client.submit_global_heap(MemoryAllocation::Automatic, GlobalHeap::ManualMib(3072));
    let commit = futures::executor::block_on(reply).unwrap().unwrap();
    window.update(|w, cx| {
        view.update(cx, |view, cx| {
            view.apply_settings_commit(Some(&commit), w, cx)
        });
    });
    let message =
        |key| app.read(|cx| crate::i18n::interpolate(tr(cx, key), &[("value", "3072 MiB")]));
    window.run_until_parked();
    assert!(visible_text(
        &mut window,
        &message("instances.memory.override-hint")
    ));
    assert!(visible_text(&mut window, "1536"));
    click(&mut window, "save-memory");
    wait_until(&mut window, "manual save", save_finished);
    choose(&mut window, "instances.memory.inherit");
    click(&mut window, "save-memory");
    wait_until(&mut window, "saved inheritance", save_finished);
    let inherited = SharedString::from(message("instances.memory.inherited"));
    window.update(|w, cx| {
        assert_eq!(w.notifications(cx).len(), 2);
        w.remove_notification1::<NotificationType>(
            (inherited, NotificationType::Success as usize),
            cx,
        );
    });
    app.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    window.run_until_parked();
    window.update(|w, cx| assert_eq!(w.notifications(cx).len(), 1));
    assert!(!visible_text(
        &mut window,
        &message("instances.memory.inherited")
    ));
    assert!(visible_text(
        &mut window,
        &message("instances.memory.inherit-hint")
    ));
    app.quit();
}

#[test]
fn instance_memory_saves_and_restores_inheritance_without_leaving_settings() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(680.), px(560.)));
    click(&mut window, "tile-cover:Alpha");
    let directory = app.read(|cx| selected_directory(view.read(cx)));
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    assert!(!save_enabled(&mut window));
    choose(&mut window, "instances.memory.manual");
    wait_for(&mut window, "maximum-heap");
    let maximum = window.debug_bounds("maximum-heap").unwrap();
    let save = window.debug_bounds("save-memory").unwrap();
    assert!(maximum.bottom() <= save.top() && save.bottom() <= px(560.));
    window.update(|w, _| {
        assert!(
            accessibility_snapshots(w)
                .iter()
                .any(|node| node.visible() && node.bounds() == save)
        );
    });
    assert_eq!(maximum.right(), save.right());
    edit_heap(&mut window, "8");
    assert!(!save_enabled(&mut window));
    edit_heap(&mut window, "2 0 4 8");
    assert!(save_enabled(&mut window));
    window.simulate_keystrokes("enter");
    wait_until(&mut window, "saved override", save_finished);
    assert_eq!(
        profile::read(&directory).unwrap().unwrap().memory(),
        MaximumHeap::new(2048)
    );
    choose(&mut window, "instances.memory.inherit");
    click(&mut window, "save-memory");
    wait_until(&mut window, "saved inheritance", save_finished);
    assert_eq!(profile::read(&directory).unwrap().unwrap().memory(), None);
    click(&mut window, "instance-settings-close");
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    assert!(window.debug_bounds("maximum-heap").is_none());
    app.quit();
}

#[test]
fn a_second_save_can_precede_the_first_instance_update() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    let directory = window.update(|_, cx| {
        view.update(cx, |view, _| {
            // Keep the list at its initial snapshot until both saves have completed.
            view.instance_subscriptions.clear();
            selected_directory(view)
        })
    });
    choose(&mut window, "instances.memory.manual");
    for (keys, mib) in [("2 0 4 8", 2048), ("1 5 3 6", 1536)] {
        edit_heap(&mut window, keys);
        click(&mut window, "save-memory");
        wait_until(&mut window, "saved override", |window| {
            assert!(
                !retry_visible(window),
                "save rejected while the list was stale"
            );
            save_finished(window)
        });
        assert_eq!(
            profile::read(&directory).unwrap().unwrap().memory(),
            MaximumHeap::new(mib)
        );
    }
    app.quit();
}

#[test]
fn instance_memory_discard_confirmation_preserves_or_drops_the_draft() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, _, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(900.)));
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    choose(&mut window, "instances.memory.manual");
    click(&mut window, "instance-settings-close");
    choose(&mut window, "instances.memory.keep");
    assert!(save_enabled(&mut window));
    click(&mut window, "cancel-memory");
    choose(&mut window, "instances.memory.discard");
    assert!(!save_enabled(&mut window));
    assert!(window.debug_bounds("maximum-heap").is_none());
    choose(&mut window, "instances.memory.manual");
    window.simulate_keystrokes("escape");
    choose(&mut window, "instances.memory.discard");
    window.run_until_parked();
    wait_for(&mut window, "instance-detail-settings");
    assert!(window.debug_bounds("instance-settings").is_none());
    app.quit();
}

#[test]
fn instance_memory_conflict_keeps_input_for_retry() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    let directory = app.read(|cx| selected_directory(view.read(cx)));
    let original = profile::read(&directory).unwrap().unwrap();
    click(&mut window, "instance-detail-settings");
    choose(&mut window, "instances.memory.manual");
    edit_heap(&mut window, "1 0 2 4");
    let other = MaximumHeap::new(2048);
    profile::set_memory_if_current(&directory, original.id(), None, other, || true).unwrap();
    click(&mut window, "save-memory");
    wait_until(&mut window, "retry action", retry_visible);
    profile::set_memory_if_current(&directory, original.id(), other, None, || true).unwrap();
    click(&mut window, "save-memory");
    wait_until(&mut window, "retried override", save_finished);
    assert_eq!(
        profile::read(&directory).unwrap().unwrap().memory(),
        MaximumHeap::new(1024)
    );
    app.quit();
}

fn retry_visible(window: &mut VisualTestContext) -> bool {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .iter()
            .any(|node| node.visible() && node.label() == Some(tr(cx, "instances.memory.retry")))
    })
}

#[test]
fn java_reload_is_disabled_without_a_data_directory() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    let java = app.read(|cx| view.read(cx).java.clone());
    window.update(|_, cx| java.update(cx, |panel, cx| panel.reload(None, cx)));
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    assert!(!button_enabled(&mut window, "instance-java-retry"));
    app.quit();
}

#[test]
fn instance_memory_readonly_mode_disables_the_editor() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let data = super::DataDir::isolated(root.path()).unwrap();
    let path = data.document(axlauncher_storage::Document::Settings);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"schema_version":2,"data":{}}"#).unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    assert!(app.read(|cx| view.read(cx).settings_readonly()));
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    choose(&mut window, "instances.memory.manual");
    assert!(!save_enabled(&mut window));
    assert!(window.debug_bounds("maximum-heap").is_none());
    window.update(|w, cx| {
        let nodes = accessibility_snapshots(w);
        let tab = nodes
            .iter()
            .find(|n| n.label() == Some(tr(cx, "instances.memory.manual")))
            .unwrap();
        assert_eq!(tab.disabled(), Some(true));
    });
    click(&mut window, "instance-settings-close");
    app.quit();
}

#[test]
fn instance_memory_slider_updates_only_the_open_instance() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(900.)));
    click(&mut window, "tile-cover:Alpha");
    let path = app.read(|cx| selected_directory(view.read(cx)));
    click(&mut window, "instance-detail-settings");
    choose(&mut window, "instances.memory.manual");
    choose(&mut window, "settings.memory.editor.slider-name");
    window.simulate_keystrokes("home");
    click(&mut window, "save-memory");
    wait_until(&mut window, "slider override", save_finished);
    assert_eq!(
        profile::read(&path).unwrap().unwrap().memory(),
        MaximumHeap::new(MaximumHeap::MINIMUM_MIB)
    );
    click(&mut window, "instance-settings-close");
    click(&mut window, "instance-content-back");
    click(&mut window, "tile-cover:Beta");
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    assert!(!save_enabled(&mut window));
    assert!(window.debug_bounds("maximum-heap").is_none());
    app.quit();
}
