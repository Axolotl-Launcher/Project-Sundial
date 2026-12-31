use std::rc::Rc;

use crate::seed_map::tests::{map_button, map_window};
use axlauncher_storage::DataDir;
use axlauncher_ui::{
    ElementId, ListOffset, Modifiers, WindowOptions, accessibility_snapshots, kit, px, size,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

fn result(i: u32) -> search::Match {
    search::Match {
        marker: Marker {
            kind: Feature::TrailRuins,
            at: [608, 32],
            ship: None,
        },
        container: serde_json::from_value(serde_json::json!({
            "id": i + 1000, "piece": 0, "type": "suspicious_gravel", "x": 620, "y": 64, "z": 40
        }))
        .unwrap(),
        items: vec![
            serde_json::from_value(serde_json::json!({
                "id": "minecraft:emerald", "count": 1
            }))
            .unwrap(),
        ],
        estimated: false,
        position_estimated: false,
    }
}

fn long_search(
    map: &mut SeedMap,
    root: DataRoot,
    window: &mut Window,
    cx: &mut Context<'_, SeedMap>,
) -> Entity<AreaPanel> {
    map.root = Some(root);
    map.world = Some(World::new("12345", "26.4", Dimension::Overworld, 64).unwrap());
    let rect = [[512, 0], [639, 127]];
    map.area.selected = Some(rect);
    map.open_analysis(rect, window, cx);
    let panel = map.area.panel.clone().unwrap();
    panel.update(cx, |panel, cx| {
        let mut tally = search::Tally::default();
        tally.matches.extend((0..1800).map(result));
        tally.query = "emerald".into();
        panel.tab = AreaTab::Loot;
        panel
            .query
            .update(cx, |query, cx| query.set_value("emerald", window, cx));
        panel.loot = Some(tally);
        panel.status = Status::Complete;
        cx.notify();
    });
    cx.notify();
    panel
}

fn jump_to_result(panel: &Entity<AreaPanel>, window: &mut VisualTestContext, index: usize) {
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        panel.update(cx, |area, cx| {
            assert_eq!(area.scroll.item_count(), 1801);
            area.scroll.scroll_to(ListOffset {
                item_ix: 1 + index,
                offset_in_item: px(0.),
            });
            cx.notify();
        });
    });
    window.run_until_parked();
}

#[test]
fn result_cards_are_virtualized_and_new_batches_keep_the_reading_position() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (mut window, lab) = map_window(&app, true)?;
    window.simulate_resize(size(px(1330.), px(930.)));
    let panel = window.update(|w, cx| lab.update(cx, |map, cx| long_search(map, root, w, cx)));
    jump_to_result(&panel, &mut window, 1234);
    let target = ("area-source", 1234_usize);
    let before = map_button(&mut window, target);
    let drawn = window.update(|w, _| {
        accessibility_snapshots(w).iter().filter(|node| {
            matches!(node.path().last(), Some(ElementId::NamedInteger(name, _)) if name.as_ref() == "area-source")
        }).count()
    });
    assert!((1..20).contains(&drawn));
    app.update(|cx| {
        panel.update(cx, |area, cx| {
            area.loot
                .as_mut()
                .unwrap()
                .matches
                .extend((1800..2000).map(result));
            cx.notify();
        })
    });
    let after = map_button(&mut window, target);
    assert_eq!(before, after);
    app.read(|cx| assert_eq!(panel.read(cx).scroll.item_count(), 2001));
    let top = map_button(&mut window, "area-top");
    window.simulate_click(top.center(), Modifiers::default());
    let search = map_button(&mut window, "area-search");
    assert!(search.center().y < px(930.));
    app.quit();
    Ok(())
}

#[test]
fn closing_a_source_restores_the_area_query_and_card_without_moving_the_map() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (mut window, lab) = map_window(&app, true)?;
    window.simulate_resize(size(px(1320.), px(920.)));
    let panel = window.update(|w, cx| lab.update(cx, |map, cx| long_search(map, root, w, cx)));
    jump_to_result(&panel, &mut window, 754);
    let target = ("area-source", 754_usize);
    let before = map_button(&mut window, target);
    let camera = app.read(|cx| lab.read(cx).camera);
    window.simulate_click(before.center(), Modifiers::default());
    let back = map_button(&mut window, "close-structure");
    app.read(|cx| {
        let map = lab.read(cx);
        assert_eq!(map.selected_marker(), Some(result(754).marker));
        assert_eq!(map.area.panel.as_ref(), Some(&panel));
    });
    window.simulate_click(back.center(), Modifiers::default());
    let after = map_button(&mut window, target);
    assert_eq!(before, after);
    app.read(|cx| {
        let map = lab.read(cx);
        assert_eq!(map.camera.scale, camera.scale);
        assert_eq!(map.camera.center, camera.center);
        assert_eq!(panel.read(cx).query.read(cx).value().as_ref(), "emerald");
        assert!(map.details.is_none());
    });
    app.quit();
    Ok(())
}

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
            ["Chiseled Soulshale", "雕纹灵魂页岩"],
        ),
        ("music_disc_flurry", ["Music Disc", "音乐唱片"]),
    ] {
        assert_eq!(items.pixels(id).unwrap().dimensions(), (32, 32));
        assert_eq!(["en-US", "zh-CN"].map(|lang| items.name(id, lang)), labels);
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
