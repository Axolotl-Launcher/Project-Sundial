// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn minecraft_upgrade_opens_from_settings_and_only_offers_a_workspace_copy() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(".minecraft");
    let directory = root.join("versions/External");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("External.json"),
        r#"{"id":"External","clientVersion":"1.20.1"}"#,
    )
    .unwrap();
    let launcher = temp.path().join("launcher");
    let data = DataDir::isolated(&launcher).unwrap();
    axlauncher_state::locations::update_locations(&data, |locations| {
        locations.save_minecraft_root(axlauncher_state::MinecraftRoot::new(root));
        Ok(())
    })
    .unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(&launcher, &lifecycle);
    window.simulate_resize(size(px(720.), px(620.)));
    click(&mut window, "library.search");
    window.simulate_keystrokes("e x t");
    wait_until(&mut window, "filtered external instance", |window| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("tile-cover:Alpha").is_none()
            && window.debug_bounds("tile-cover:External").is_some()
    });
    click(&mut window, "tile-cover:External");
    open_settings_action(&mut window, "instance-upgrade-open");
    wait_for(&mut window, "upgrade-profile-form");
    app.read(|cx| {
        let view = view.read(cx);
        let selected = view.instances.selected().unwrap();
        assert_eq!(selected.name(), "External");
        assert_eq!(view.page, Page::InstanceUpgrade(selected.id()));
    });
    click(&mut window, "upgrade-version-mode");
    click(&mut window, "manual-game-version");
    window.simulate_keystrokes("secondary-a 1 . 2 1 . 5");
    click(&mut window, "upgrade-check");
    click(&mut window, "upgrade-next");
    wait_for(&mut window, "upgrade-copy-name");
    assert!(window.debug_bounds("upgrade.original").is_none());
    assert!(window.debug_bounds("upgrade-apply").unwrap().bottom() <= px(620.));
    window.simulate_keystrokes("escape");
    wait_for(&mut window, "instance-detail-header");
    app.quit();
}

#[test]
fn upgrade_reviews_before_applying_and_keeps_the_original_by_default() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(620.)));
    click(&mut window, "tile-cover:Alpha");
    open_settings_action(&mut window, "instance-upgrade-open");
    wait_for(&mut window, "upgrade-profile-form");
    assert!(matches!(
        app.read(|cx| view.read(cx).page),
        Page::InstanceUpgrade(_)
    ));
    assert!(window.debug_bounds("instance-settings").is_none());
    let editor = window.debug_bounds("upgrade-editor").unwrap();
    assert!(
        editor.bottom() <= px(620.) && editor.right() <= px(720.),
        "{editor:?}"
    );
    click(&mut window, "upgrade-version-mode");
    click(&mut window, "manual-game-version");
    window.simulate_keystrokes("secondary-a 1 . 2 1 . 5");
    click(&mut window, "upgrade-check");
    click(&mut window, "upgrade-next");
    wait_for(&mut window, "upgrade-copy-name");
    assert!(window.debug_bounds("upgrade-backup").is_none());
    click(&mut window, "upgrade.original");
    wait_for(&mut window, "upgrade-backup");
    assert!(window.debug_bounds("upgrade-copy-name").is_none());
    click(&mut window, "upgrade-back");
    click(&mut window, "upgrade-next");
    wait_for(&mut window, "upgrade-backup");
    click(&mut window, "upgrade.copy");
    wait_for(&mut window, "upgrade-copy-name");
    let apply = window.debug_bounds("upgrade-apply").unwrap();
    assert!(
        apply.bottom() <= editor.bottom() && apply.right() <= editor.right(),
        "{apply:?}"
    );
    window.simulate_keystrokes("escape");
    wait_for(&mut window, "instance-detail-header");
    assert!(window.debug_bounds("upgrade-editor").is_none());
    app.quit();
}
