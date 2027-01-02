// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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

impl super::Artwork {
    pub(in crate::panel::instances::library) fn idle(&self) -> bool {
        !self.entries.values().any(super::ArtState::busy)
    }
}

#[test]
fn cached_cover_stays_visible_during_edit_and_after_cancel() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    profile::create(data.path(DataPath::Profiles), "Alpha", Game::new("1.21.11"))?;
    let entries = discover_root(&data, &InstanceRoot::Workspace).instances;
    let entry = &entries[0];
    let mut art = super::Artwork::default();
    let cover = InstanceArt::Cover;
    let mut pending = None;
    art.read(entry, cover, |request| {
        pending = Some(request);
        gpui::Task::ready(())
    });
    assert!(!art.cover_ready(entry));
    let app = TestAppContext::single();
    app.update(|cx| {
        let png = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
        let source = super::ArtworkImage::Pack(png.to_vec());
        let image = super::CachedImage::decode(source, cx.svg_renderer()).unwrap();
        assert!(art.complete(pending.unwrap(), Some(Ok(Some(image))), cx));
        let original = art.image(entry, cover).unwrap();
        art.begin_frame();
        let edit = art.begin_edit(entry, cover).unwrap();
        assert!(art.cover_ready(entry));
        assert!(art.begin_edit(entry, cover).is_none());
        assert!(art.complete(edit, None, cx));
        assert!(art.cover_ready(entry));
        assert!(std::sync::Arc::ptr_eq(
            &original,
            &art.image(entry, cover).unwrap()
        ));
    });
    Ok(())
}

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
    let app = TestAppContext::single();
    for (index, entry) in entries.iter().rev().enumerate() {
        assert!(!art.cover_ready(entry));
        let request = art.begin_edit(entry, cover).unwrap();
        assert!(!art.cover_ready(entry));
        let image =
            futures::executor::block_on(load_artwork(cover, &lifecycle.events(), entry)).unwrap();
        app.update(|cx| {
            let decoded =
                image.map(|image| super::CachedImage::decode(image, cx.svg_renderer()).unwrap());
            assert_eq!(art.complete(request, Some(Ok(decoded)), cx), index == 0);
        });
        assert!(art.cover_ready(entry));
    }
    for entry in &entries {
        let expected = if entry.location().directory() == first {
            &fabric[..]
        } else {
            &forge[..]
        };
        let image = art.state(entry, cover).unwrap().image.as_ref().unwrap();
        assert_eq!(
            image.pixels.id,
            super::Image::from_bytes(super::ImageFormat::Png, expected.to_vec()).id()
        );
    }
    art.begin_frame();
    let edit = art.begin_edit(&entries[0], cover).unwrap();
    assert!(!art.state(&entries[1], cover).unwrap().busy());
    app.update(|cx| assert!(art.complete(edit, Some(Ok(None)), cx)));
    assert!(art.image(&entries[0], cover).is_none());
    assert!(art.cover_ready(&entries[0]));
    assert!(art.image(&entries[1], cover).is_some());
    art.require(&entries[1], cover);
    app.update(|cx| assert!(art.reconcile(cx).is_empty()));
    assert!(art.state(&entries[0], cover).is_none());
    assert!(!art.cover_ready(&entries[0]));
    Ok(())
}

#[test]
fn home_switches_between_a_default_cover_and_installed_pack_artwork() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let profiles = data.path(DataPath::Profiles);
    for name in ["Alpha", "Bravo", "Charlie", "Delta", "Echo"] {
        profile::create(profiles, name, Game::new("1.21.11"))?;
    }
    add_pack(profiles)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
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
    app.read(|cx| assert_home_demand(view.read(cx)));
    super::super::tests::wait_for(&mut window, "home-instance-cover");
    verify_default(&app, &view);
    click(&mut window, "home-instance-picker");
    choose(&mut window, "Pack");
    assert_eq!(selected(), "Pack");
    wait_for_pack(&mut window, &app, &view);
    verify_cover_fade(&mut window);
    app.read(|cx| {
        let root = view.read(cx);
        let entry = root.instances.selected().unwrap();
        let state = root.library.art.state(entry, InstanceArt::Cover).unwrap();
        assert!(state.image.is_some());
        assert!(!state.can_reset());
    });
    click(&mut window, "home.section.info");
    window.update(|w, cx| w.draw(cx).clear(cx));
    let cover = window.debug_bounds("home-pinned-cover").unwrap();
    let picker = window.debug_bounds("home-pinned-picker").unwrap();
    assert!(cover.left() < picker.left() && cover.right() > picker.right());
    click(&mut window, "home-pinned-picker");
    choose(&mut window, "Alpha");
    assert_eq!(selected(), "Alpha");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("home-pinned-cover").is_some());
    verify_default(&app, &view);
    app.quit();
    Ok(())
}

fn assert_home_demand(root: &RootView) {
    let entries = &root.library.art.entries;
    let covers = entries
        .keys()
        .filter(|key| key.kind == InstanceArt::Cover)
        .collect::<Vec<_>>();
    assert_eq!(covers.len(), 1);
    assert!(root.instances.is_selected(&covers[0].directory));
    let pack = root
        .instances
        .entries()
        .find(|e| e.name() == "Pack")
        .unwrap();
    assert!(root.library.art.state(pack, InstanceArt::Icon).is_none());
}

#[test]
fn visible_rows_request_only_icons_and_scrolling_drops_old_covers() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let lifecycle = DesktopLifecycle::start()?;
    let (app, view, mut window) = super::super::tests::library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(640.), px(540.)));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let visible = |name: &str| {
        app.read(|cx| {
            let root = view.read(cx);
            let entry = root.instances.entries().find(|e| e.name() == name).unwrap();
            root.library.art.state(entry, InstanceArt::Cover).is_some()
        })
    };
    assert!(visible("Alpha"));
    assert!(!visible("Gamma"));
    window.update(|w, cx| {
        let scroll = &view.read(cx).library.scroll;
        scroll.set_offset(gpui::point(px(0.), -scroll.max_offset().y));
        w.draw(cx).clear(cx);
    });
    super::super::tests::wait_until(&mut window, "last cover", |window| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        visible("Gamma")
    });
    assert!(!visible("Alpha"));
    click(&mut window, "instances.view-list");
    app.read(|cx| {
        let art = &view.read(cx).library.art;
        assert!(!art.entries.is_empty());
        assert!(art.entries.keys().all(|key| key.kind == InstanceArt::Icon));
    });
    app.quit();
    Ok(())
}

#[test]
fn cancelled_reads_cannot_replace_new_edits_or_resurrect_discarded_images() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    profile::create(data.path(DataPath::Profiles), "Alpha", Game::new("1.21.11"))?;
    let entries = discover_root(&data, &InstanceRoot::Workspace).instances;
    let entry = &entries[0];
    let app = TestAppContext::single();
    let mut art = super::Artwork::default();
    let kind = InstanceArt::Cover;
    let mut old = None;
    art.read(entry, kind, |request| {
        old = Some(request);
        gpui::Task::ready(())
    });
    app.update(|cx| {
        art.invalidate(cx);
        let edit = art.begin_edit(entry, kind).unwrap();
        assert!(!art.complete(old.unwrap(), Some(Err("obsolete".into())), cx));
        assert!(art.state(entry, kind).unwrap().busy());
        assert!(art.reconcile(cx).is_empty());
        assert!(art.complete(edit, Some(Ok(None)), cx));
        assert!(!art.state(entry, kind).unwrap().can_reset());
        assert!(art.reconcile(cx).is_empty());
        assert!(art.state(entry, kind).is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn shared_pixels_outlive_a_reset_but_not_the_last_visible_owner() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    for name in ["Alpha", "Bravo"] {
        profile::create(data.path(DataPath::Profiles), name, Game::new("1.21.11"))?;
    }
    let entries = discover_root(&data, &InstanceRoot::Workspace).instances;
    let app = TestAppContext::single();
    let mut art = super::Artwork::default();
    let cover = InstanceArt::Cover;
    let png = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
    let sources = [
        super::ArtworkImage::Custom(png.to_vec()),
        super::ArtworkImage::Pack(png.to_vec()),
    ];
    for (index, (entry, source)) in entries.iter().zip(sources).enumerate() {
        let key = art.begin_edit(entry, cover).unwrap();
        app.update(|cx| {
            let image = super::CachedImage::decode(source, cx.svg_renderer()).unwrap();
            assert_eq!(art.complete(key, Some(Ok(Some(image))), cx), index == 0);
        });
    }
    assert!(art.state(&entries[0], cover).unwrap().can_reset());
    assert!(!art.state(&entries[1], cover).unwrap().can_reset());
    let pixels = std::sync::Arc::downgrade(&art.image(&entries[0], cover).unwrap());
    art.begin_frame();
    let reset = art.begin_edit(&entries[0], cover).unwrap();
    app.update(|cx| assert!(art.complete(reset, Some(Ok(None)), cx)));
    assert!(pixels.upgrade().is_some());
    app.update(|cx| assert!(art.reconcile(cx).is_empty()));
    assert!(pixels.upgrade().is_none());
    app.quit();
    Ok(())
}

fn wait_for_pack(
    window: &mut VisualTestContext,
    app: &TestAppContext,
    view: &gpui::Entity<RootView>,
) {
    super::super::tests::wait_until(window, "pack artwork", |_| {
        app.read(|cx| {
            let root = view.read(cx);
            root.library
                .art
                .image(root.instances.selected().unwrap(), InstanceArt::Cover)
                .is_some()
        })
    });
}

fn verify_default(app: &TestAppContext, view: &gpui::Entity<RootView>) {
    app.read(|cx| {
        let root = view.read(cx);
        let instance = root.instances.selected().unwrap();
        assert!(
            root.library
                .art
                .image(instance, InstanceArt::Cover)
                .is_none()
        );
        assert!(std::sync::Arc::ptr_eq(
            &super::default_cover(instance),
            &super::default_cover(instance)
        ));
    });
}

fn verify_cover_fade(window: &mut VisualTestContext) {
    for (palette, color, opacity) in [
        (Palette::Light, 0xFFFFFF, 0.97),
        (Palette::Dark, 0x11101D, 0.97),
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
