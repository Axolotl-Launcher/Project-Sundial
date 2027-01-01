// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::{
    Marker,
    tests::{map_button, map_window},
};
use axlauncher_storage::DataDir;
use gpui::{Modifiers, TestAppContext, px, size};

#[test]
fn compact_pack_menu_preserves_the_map_and_cancel_restores_focus() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let temp = tempfile::tempdir()?;
    let root = DataDir::isolated(temp.path())?;
    window.simulate_resize(size(px(515.), px(508.)));
    window.update(|_, cx| {
        panel.update(cx, |map, _| map.root = Some(root.into()));
    });
    window.run_until_parked();
    let before = app.read(|cx| panel.read(cx).camera.bounds);
    let open = map_button(&mut window, "map-data-packs");
    window.simulate_click(open.center(), Modifiers::default());
    let folder = map_button(&mut window, "map-pack-folder");
    let archive = map_button(&mut window, "map-pack-archive");
    assert!(folder.left() >= archive.right());
    assert!(folder.right() <= px(515.));
    window.simulate_click(folder.center(), Modifiers::default());
    assert!(app.did_prompt_for_paths());
    app.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files);
        None
    });
    window.run_until_parked();
    window.update(|window, cx| {
        let map = panel.read(cx);
        assert!(map.packs.loading.is_none());
        assert!(map.packs.active.is_none() && map.notice.is_none());
        assert_eq!(map.camera.bounds, before);
        assert!(map.focus.is_focused(window));
    });
    app.quit();
    Ok(())
}

#[test]
fn failed_import_preserves_the_pin_and_uses_no_vanilla_inspector_for_pack_starts()
-> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let marker = Marker {
        kind: Feature::DataPack(15),
        at: [-224, 528],
        ship: None,
    };
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            map.world = Some(map.configured_world(map.dimension, cx).unwrap());
            map.camera.move_to(marker.at.map(f64::from));
            map.camera.scale = 2.;
            map.select_marker(marker, window, cx);
            assert!(map.details.is_none());
            let failure = Import {
                world: None,
                packs: Err("demo:invalid".to_owned()),
            };
            map.loaded(Ok(Some(failure)), window, cx);
            assert!(map.notice.as_deref().unwrap().contains("demo:invalid"));
            assert_eq!(map.selected_marker(), Some(marker));
            assert_eq!(map.camera.center, marker.at.map(f64::from));
            assert_eq!(map.camera.scale, 2.);
        })
    });
    window.run_until_parked();
    map_button(&mut window, "map-teleport");
    map_button(&mut window, "map-draft-marker");
    app.quit();
    Ok(())
}
