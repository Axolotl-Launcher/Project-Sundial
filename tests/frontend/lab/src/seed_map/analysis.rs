use std::rc::Rc;

use axlauncher_storage::DataDir;
use axlauncher_ui::{WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

#[test]
fn ice_caves_and_new_loot_have_art_and_localized_labels() {
    use crate::seed_map::{biomes::biome, items::Items};

    assert_eq!(biome(189), (0x37C5C8, "seed-map.biome.ice-caves"));
    let directory = tempfile::tempdir().unwrap();
    let root: DataRoot = DataDir::isolated(directory.path()).unwrap().into();
    let items = Items::load(&root).unwrap();
    for (id, labels) in [
        (
            "minecraft:chiseled_soulshale",
            ["Chiseled Soulshale", "雕纹灵魂页岩", "浮雕靈魂頁岩"],
        ),
        ("music_disc_flurry", ["Music Disc", "音乐唱片", "唱片"]),
    ] {
        assert_eq!(items.pixels(id).unwrap().dimensions(), (32, 32));
        assert_eq!(
            ["en-US", "zh-CN", "zh-TW"].map(|lang| items.name(id, lang)),
            labels
        );
    }
}

#[test]
fn map_loads_items_only_for_open_panels_and_discards_pending_work_on_close() -> gpui::Result<()> {
    let dir = tempfile::tempdir()?;
    let app = TestAppContext::single();
    let (handle, lab) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let world = World::new("1", "1.21.3", Dimension::Overworld, 64).unwrap();
    let root = DataDir::isolated(dir.path())?.into();
    window.update(|window, cx| {
        lab.update(cx, |lab, cx| {
            lab.root = Some(root);
            lab.open_analysis([[0, 0], [31, 31]], window, cx);
            assert!(lab.items_loading.is_none());
            lab.world = Some(world);
            let spawn = crate::seed_map::Marker {
                kind: Feature::Spawn,
                at: [0, 0],
                ship: None,
            };
            lab.select_marker(spawn, window, cx);
            assert!(lab.items_loading.is_none());
            lab.open_analysis([[0, 0], [31, 31]], window, cx);
            assert!(lab.area.panel.is_some());
            assert!(lab.items_loading.is_some());
            lab.mode = Mode::Ores;
            lab.load_icons(cx);
            lab.close(cx);
        });
    });
    app.run_until_parked();
    app.read(|cx| {
        let lab = lab.read(cx);
        assert!(lab.items_loading.is_none());
        assert!(!lab.items.read(cx).is_loaded());
        assert!(lab.ores.progress().is_none());
        assert!(!lab.icons.is_loaded());
        assert!(lab.icons_loading.is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn leaving_lab_cancels_area_work_and_keeps_partial_results() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    let world = World::new("1", "1.21.3", Dimension::Overworld, 64).unwrap();
    let rect = [[0, 0], [31, 31]];
    let app = TestAppContext::single();
    let (handle, lab) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let running = Rc::new(());
    let analysis = window.update(|window, cx| {
        lab.update(cx, |lab, cx| {
            lab.root = Some(root);
            lab.world = Some(world);
            lab.area.selected = Some(rect);
            lab.open_analysis(rect, window, cx);
            lab.area.panel.clone().unwrap()
        })
    });

    app.update(|cx| {
        analysis.update(cx, |panel, cx| {
            start_pending_run(panel, cx, Rc::clone(&running))
        })
    });
    app.run_until_parked();
    assert_eq!(Rc::strong_count(&running), 2);
    let icon = app.read(|cx| {
        let items = lab.read(cx).items.read(cx);
        let icon = items.icon("dirt").unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &icon,
            &items.icon("minecraft:dirt").unwrap()
        ));
        std::sync::Arc::downgrade(&icon)
    });

    app.update(|cx| lab.update(cx, SeedMap::close));
    app.run_until_parked();
    app.read(|cx| {
        let panel = analysis.read(cx);
        assert_eq!(panel.status, Status::Canceled);
        assert_eq!(panel.progress.done, 1.);
        assert_eq!(lab.read(cx).area.selected, Some(rect));
    });
    assert_eq!(Rc::strong_count(&running), 1);
    assert!(icon.upgrade().is_none());
    app.quit();
    Ok(())
}

fn start_pending_run(panel: &mut AreaPanel, cx: &mut Context<'_, AreaPanel>, running: Rc<()>) {
    panel.begin(4, false);
    panel.progress.done = 1.;
    panel.track(cx.spawn(async move |_, _| {
        std::future::pending::<()>().await;
        drop(running);
    }));
}

#[test]
fn map_releases_marker_variants_and_biomes_and_reloads_them() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (_, lab) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let marker = crate::seed_map::Marker {
        kind: Feature::Spawn,
        at: [0, 0],
        ship: None,
    };
    for _ in 0..2 {
        app.update(|cx| lab.update(cx, SeedMap::load_icons));
        app.run_until_parked();
        let images = app.read(|cx| {
            let lab = lab.read(cx);
            assert!(lab.icons_loading.is_none());
            [
                lab.icons.get(marker),
                lab.icons.poi(marker, false),
                lab.icons.poi(marker, true),
                lab.icons.biome(crate::seed_map::biomes::BIOMES[0].id),
                lab.icons.biome(189),
            ]
            .map(|image| std::sync::Arc::downgrade(&image.unwrap()))
        });
        app.update(|cx| lab.update(cx, SeedMap::close));
        app.read(|cx| assert!(!lab.read(cx).icons.is_loaded()));
        app.run_until_parked();
        assert!(images.iter().all(|image| image.upgrade().is_none()));
    }
    app.quit();
    Ok(())
}
