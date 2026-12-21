// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Artwork, Images, Provider};
use crate::panel::RootView;
use axlauncher_content_render::ContentRenderer;
use axlauncher_core::desktop::{instance_discovery::discover_root, instance_model::InstanceRoot};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::{App, AppContext, Palette, WindowOptions, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use std::sync::mpsc;

#[test]
fn home_switches_instances_with_an_uncached_pack_icon() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let profiles = data.path(DataPath::Profiles);
    // Keep the pack outside the five recent rows so only the picker requests its icon.
    for name in ["Alpha", "Bravo", "Charlie", "Delta", "Echo"] {
        profile::create(profiles, name, Game::new("1.21.11"))?;
    }
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1200.), px(850.)));
    add_pack(profiles)?;
    let discovery = discover_root(&data, &InstanceRoot::Workspace);
    let requests = view.update(&mut window, |root, cx| {
        root.instances
            .replace_root(&InstanceRoot::Workspace, discovery);
        let requests = install_art(&mut root.library.art, cx);
        cx.notify();
        requests
    });
    let selected = || {
        app.read(|cx| {
            view.read(cx)
                .instances
                .selected()
                .unwrap()
                .name()
                .to_owned()
        })
    };
    window.run_until_parked();
    assert_eq!(selected(), "Alpha");
    assert!(requests.try_recv().is_err());
    click(&mut window, "home-instance-picker");
    assert_eq!(requests.try_recv().unwrap(), "https://example.org/icon.png");
    choose(&mut window, "Pack");
    assert_eq!(selected(), "Pack");
    click(&mut window, "home.section.info");
    click(&mut window, "home-pinned-picker");
    choose(&mut window, "Alpha");
    assert_eq!(selected(), "Alpha");
    app.quit();
    Ok(())
}

fn install_art(art: &mut Artwork, cx: &mut App) -> mpsc::Receiver<String> {
    const ICON: &[u8] =
        include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
    let (loaded, requests) = mpsc::channel();
    art.images = ContentRenderer::new(move |url| {
        loaded.send(url).unwrap();
        async { Ok(ICON.to_vec()) }
    })
    .images(cx);
    art.store_project(
        (Provider::Modrinth, "fixture".into()),
        Some(Images {
            cover: None,
            icon: Some("https://example.org/icon.png".into()),
        }),
    );
    requests
}

fn add_pack(profiles: &std::path::Path) -> gpui::Result<()> {
    let directory = profile::create(profiles, "Pack", Game::new("1.21.11"))?;
    let link = serde_json::from_value(serde_json::json!({
        "project": "modrinth:fixture", "version": "modrinth:release",
        "version_label": "1.0", "file_name": "pack.mrpack",
        "archive_sha1": "b".repeat(40), "options": []
    }))?;
    let pack = profile::read(&directory)?.unwrap().with_pack(link);
    profile::save(&directory, &pack)?;
    Ok(())
}

fn click(window: &mut VisualTestContext, selector: &'static str) {
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    let button = window.debug_bounds(selector).expect(selector);
    window.simulate_click(button.center(), Modifiers::default());
    window.run_until_parked();
}

fn choose(window: &mut VisualTestContext, name: &str) {
    let row = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.visible()
                    && node.role() == Some(gpui::Role::MenuItem)
                    && node.label() == Some(name)
            })
            .expect("instance is selectable")
            .bounds()
    });
    window.simulate_click(row.center(), Modifiers::default());
    window.run_until_parked();
}
