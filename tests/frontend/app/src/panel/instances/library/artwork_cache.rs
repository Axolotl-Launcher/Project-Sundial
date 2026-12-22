// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::InstanceArt;
use crate::panel::RootView;
use axlauncher_core::desktop::{
    events::DesktopLifecycle, instance_discovery::discover_root, instance_model::InstanceRoot,
    instance_queries::load_artwork,
};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath, InstanceFiles};
use axlauncher_ui::{ActiveTheme, AppContext, Palette, WindowOptions, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn duplicate_profile_ids_keep_images_and_edits_in_their_own_directories() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let profiles = data.path(DataPath::Profiles);
    let first = profile::create(profiles, "Alpha", Game::new("1.21.11"))?;
    let second = profile::create(profiles, "Bravo", Game::new("1.21.11"))?;
    profile::save(&second, &profile::read(&first)?.unwrap())?;
    let fabric = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
    let forge = include_bytes!("../../../../../../../frontend/ui/assets/loaders/neoforge.png");
    let cover = InstanceArt::Cover;
    InstanceFiles::new(&first).set_pack_artwork(cover, fabric)?;
    InstanceFiles::new(&second).set_pack_artwork(cover, forge)?;
    let entries = discover_root(&data, &InstanceRoot::Workspace).instances;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].id(), entries[1].id());

    let lifecycle = DesktopLifecycle::start()?;
    let mut art = super::Artwork::default();
    let requests = art.requests(entries.iter());
    assert_eq!(requests.len(), 4);
    for (key, entry) in requests.into_iter().rev() {
        let request = load_artwork(key.kind, &lifecycle.events(), &entry);
        let image = futures::executor::block_on(request).unwrap();
        art.complete(key, Some(Ok(image)));
    }
    for entry in &entries {
        let expected = if entry.location().directory() == first {
            &fabric[..]
        } else {
            &forge[..]
        };
        assert_eq!(art.image(entry, cover).unwrap().bytes, expected);
    }
    let edit = art.begin_edit(&entries[0], cover).unwrap();
    assert!(!art.state(&entries[1], cover).unwrap().busy());
    art.complete(edit, Some(Ok(None)));
    assert!(art.image(&entries[0], cover).is_none());
    assert!(art.image(&entries[1], cover).is_some());
    assert!(art.requests(entries[1..].iter()).is_empty());
    assert!(art.state(&entries[0], cover).is_none());
    Ok(())
}

#[test]
fn home_switches_between_an_empty_cover_and_installed_pack_artwork() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let profiles = data.path(DataPath::Profiles);
    for name in ["Alpha", "Bravo", "Charlie", "Delta", "Echo"] {
        profile::create(profiles, name, Game::new("1.21.11"))?;
    }
    add_pack(profiles)?;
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
    assert!(window.debug_bounds("home-instance-cover").is_none());
    click(&mut window, "home-instance-picker");
    choose(&mut window, "Pack");
    assert_eq!(selected(), "Pack");
    super::super::tests::wait_for(&mut window, "home-instance-cover");
    verify_cover_fade(&mut window);
    app.read(|cx| {
        let root = view.read(cx);
        let entry = root.instances.selected().unwrap();
        let state = root.library.art.state(entry, InstanceArt::Cover).unwrap();
        assert!(state.image.is_some());
        assert!(!state.can_reset());
    });
    click(&mut window, "home.section.info");
    click(&mut window, "home-pinned-picker");
    choose(&mut window, "Alpha");
    assert_eq!(selected(), "Alpha");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("home-instance-cover").is_none());
    app.quit();
    Ok(())
}

fn verify_cover_fade(window: &mut VisualTestContext) {
    for (palette, color, opacity) in [
        (Palette::Light, 0xFFFFFF, 0.98),
        (Palette::Dark, 0x131418, 0.97),
    ] {
        let (quads, scale, background) = window.update(|w, cx| {
            palette.apply(cx);
            w.draw(cx).clear(cx);
            (w.painted_quads(), w.scale_factor(), cx.theme().background)
        });
        let bounds = window
            .debug_bounds("home-instance-cover")
            .unwrap()
            .scale(scale);
        let tint = gpui::Hsla::from(gpui::rgb(color));
        let fade = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(tint.opacity(opacity), 0.),
            gpui::linear_color_stop(background, 1.),
        );
        assert!(
            quads.iter().any(|q| {
                q.bounds.bottom() == bounds.bottom()
                    && q.bounds.size.width == bounds.size.width
                    && q.background == fade
            }),
            "{palette:?} cover must fade into the workspace"
        );
    }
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
    let files = InstanceFiles::new(&directory);
    let png = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
    files.set_pack_artwork(InstanceArt::Cover, png)?;
    files.set_pack_artwork(InstanceArt::Icon, png)?;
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
