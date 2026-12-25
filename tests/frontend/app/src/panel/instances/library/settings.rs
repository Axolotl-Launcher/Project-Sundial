// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DesktopLifecycle, Modifiers, VisualTestContext, click, library_window, profile, px, size, tr,
    wait_for, wait_until,
};
use axlauncher_core::desktop::settings::MaximumHeap;
use axlauncher_ui::{ElementId, accessibility_snapshots};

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
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        let save = nodes
            .iter()
            .find(|node| node.path().last() == Some(&ElementId::from("save-memory")))
            .unwrap();
        save.disabled() != Some(true)
    })
}

fn edit_heap(window: &mut VisualTestContext, digits: &str) {
    choose(window, "settings.memory.editor.input-name");
    window.simulate_keystrokes("secondary-a");
    window.simulate_keystrokes(digits);
    window.run_until_parked();
}

#[test]
fn instance_memory_saves_and_restores_inheritance_without_leaving_settings() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(680.), px(560.)));
    click(&mut window, "tile-cover:Alpha");
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .selected()
            .unwrap()
            .location()
            .directory()
            .to_owned()
    });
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
    wait_until(&mut window, "saved override", |window| {
        !save_enabled(window) && window.debug_bounds("cancel-memory").is_none()
    });
    assert_eq!(
        profile::read(&directory).unwrap().unwrap().memory(),
        MaximumHeap::new(2048)
    );
    choose(&mut window, "instances.memory.inherit");
    click(&mut window, "save-memory");
    wait_until(&mut window, "saved inheritance", |window| {
        !save_enabled(window) && window.debug_bounds("cancel-memory").is_none()
    });
    assert_eq!(profile::read(&directory).unwrap().unwrap().memory(), None);
    click(&mut window, "instance-settings-close");
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "save-memory");
    assert!(window.debug_bounds("maximum-heap").is_none());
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
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .selected()
            .unwrap()
            .location()
            .directory()
            .to_owned()
    });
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
    wait_until(&mut window, "retried override", |window| {
        !save_enabled(window) && window.debug_bounds("cancel-memory").is_none()
    });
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
    let path = app.read(|cx| {
        view.read(cx)
            .instances
            .selected()
            .unwrap()
            .location()
            .directory()
            .to_owned()
    });
    click(&mut window, "instance-detail-settings");
    choose(&mut window, "instances.memory.manual");
    choose(&mut window, "settings.memory.editor.slider-name");
    window.simulate_keystrokes("home");
    click(&mut window, "save-memory");
    wait_until(&mut window, "slider override", |window| {
        !save_enabled(window) && window.debug_bounds("cancel-memory").is_none()
    });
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
