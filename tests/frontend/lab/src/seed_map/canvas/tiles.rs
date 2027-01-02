// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::SeedMap;
use axlauncher_core::desktop::seed_map::Feature;
use axlauncher_ui::AppContext;
use axlauncher_ui::{WindowOptions, kit, point, px};
use gpui::{Entity, TestAppContext, VisualTestContext};

fn origin_tile() -> Region {
    Region {
        x: 0,
        z: 0,
        scale: 4,
        preview: false,
    }
}

#[test]
fn atlas_gutter_replicates_edges_without_shifting_the_image() {
    let pixels = RgbaImage::from_fn(3, 3, |x, y| Rgba([x as u8, y as u8, 0, 255]));
    let padded = pad_edges(&pixels);
    assert_eq!(padded.dimensions(), (5, 5));
    for x in 0..5 {
        for y in 0..5 {
            assert_eq!(
                padded.get_pixel(x, y),
                pixels.get_pixel(x.clamp(1, 3) - 1, y.clamp(1, 3) - 1)
            );
        }
    }
}

#[test]
fn clearing_in_flight_tiles_allows_the_same_region_to_be_requested_again() -> gpui::Result<()> {
    let dir = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(dir.path())?.into();
    let world = World::new("1", "1.21.3", crate::seed_map::Dimension::Overworld, 64).unwrap();
    let key = origin_tile();
    let app = TestAppContext::single();
    let mut tiles = Tiles::default();
    tiles.schedule(world, key);
    assert!(tiles.next(0, root.clone(), world).is_some());
    app.update(|cx| tiles.clear(cx));
    tiles.schedule(world, key);
    assert!(tiles.next(0, root.clone(), world).is_none());
    assert_eq!(tiles.finish(0), None);
    assert!(tiles.next(0, root, world).is_some());
    assert_eq!(tiles.finish(0), Some((world, key)));
    app.quit();
    Ok(())
}

fn cache_starts(lab: &mut SeedMap, cx: &mut App, key: Region, markers: &[Marker]) {
    let tile = Tile {
        pixels: vec![0; (key.side() * key.side() * 4) as usize],
        markers: markers.to_vec(),
    };
    lab.tiles.insert(key, Raster::new(key, tile), cx);
}

fn test_camera(scale: f64) -> Camera {
    Camera {
        center: [-128., 0.],
        scale,
        bounds: axlauncher_ui::Bounds::new(
            point(px(0.), px(0.)),
            axlauncher_ui::size(px(800.), px(480.)),
        ),
        density: 1.,
    }
}

#[test]
fn zoom_keeps_one_clickable_start_until_its_own_tile_arrives() -> gpui::Result<()> {
    let (app, panel, mut window) = tiles_window()?;
    let world = World::new("12345", "26.4", crate::seed_map::Dimension::Overworld, 64).unwrap();
    let ruin = Marker {
        at: [-1, -1],
        kind: Feature::TrailRuins,
        ship: None,
    };
    let neighbor = Marker {
        at: [-257, -1],
        ..ruin
    };
    window.update(|_, cx| {
        panel.update(cx, |lab, cx| {
            lab.camera = test_camera(1.);
            let starts = [ruin, neighbor];
            cache_starts(lab, cx, Tiles::covering(ruin.at, 4), &starts);
            cache_starts(lab, cx, Tiles::covering(ruin.at, 16), &starts);
            lab.tiles.plan(world, lab.camera);
            let screen = lab.camera.screen(ruin.at);
            assert_eq!(lab.markers(), [ruin, neighbor]);
            assert_eq!(lab.marker_at(screen), Some(ruin));
            let key = Tiles::covering(ruin.at, 1);
            cache_starts(
                lab,
                cx,
                Region {
                    preview: true,
                    ..key
                },
                &[],
            );
            assert_eq!(lab.markers(), [ruin, neighbor]);
            cache_starts(lab, cx, key, &[]);
            assert_eq!(lab.marker_at(screen), None);
            assert_eq!(lab.markers(), [neighbor]);
            let next = Tiles::covering(neighbor.at, 1);
            cache_starts(lab, cx, next, &[neighbor]);
            assert_eq!(lab.markers(), [neighbor]);
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn reused_starts_obey_scale_and_layer_resets_except_for_the_active_pin() -> gpui::Result<()> {
    let (app, panel, mut window) = tiles_window()?;
    let world = World::new("12345", "26.4", crate::seed_map::Dimension::Overworld, 64).unwrap();
    let outpost = Marker {
        at: [8, 16],
        kind: Feature::Outpost,
        ship: None,
    };
    let chambers = Marker {
        at: [512, 512],
        kind: Feature::TrialChambers,
        ship: None,
    };
    window.update(|_, cx| {
        panel.update(cx, |lab, cx| {
            lab.camera = test_camera(9.);
            assert_eq!(lab.camera.level(), 16);
            cache_starts(lab, cx, origin_tile(), &[chambers, outpost]);
            lab.tiles.plan(world, lab.camera);
            assert_eq!(lab.markers(), [outpost]);
            lab.pin = Some(chambers.at);
            lab.pick = crate::seed_map::Pick::Feature(chambers);
            assert_eq!(lab.markers(), [outpost, chambers]);
            lab.tiles.reset_markers();
            lab.tiles.plan(world, lab.camera);
            assert_eq!(lab.markers(), [chambers]);
            lab.pin = None;
            assert!(lab.markers().is_empty());
        });
    });
    app.quit();
    Ok(())
}

fn tiles_window() -> gpui::Result<(TestAppContext, Entity<SeedMap>, VisualTestContext)> {
    let app = TestAppContext::single();
    let (handle, panel) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let window = VisualTestContext::from_window(handle, &app);
    window.run_until_parked();
    Ok((app, panel, window))
}

#[test]
fn toggling_layers_keeps_the_raster_and_marker_hits_follow_the_camera() -> gpui::Result<()> {
    let (app, panel, mut window) = tiles_window()?;
    let key = origin_tile();
    let village = Marker {
        kind: Feature::Village,
        at: [40, 40],
        ship: None,
    };
    let second = Marker {
        kind: Feature::Outpost,
        at: [140, 240],
        ship: None,
    };
    window.update(|_, cx| {
        panel.update(cx, |lab, cx| {
            lab.icons.load().unwrap();
            lab.layers.toggle(village.kind);
            lab.layers.toggle(second.kind);
            lab.camera.density = 1.;
            let tile = Tile {
                pixels: vec![100; 256 * 256 * 4],
                markers: vec![village, second],
            };
            lab.tiles.insert(key, Raster::new(key, tile), cx);
            assert_eq!(lab.marker_at(lab.camera.screen(village.at)), Some(village));
            lab.camera.move_to([24., 45.]);
            assert_eq!(lab.marker_at(lab.camera.screen(second.at)), Some(second));
            assert_eq!(lab.marker_at(point(px(-10.), px(-10.))), None);
            let image = lab.tiles.cache[&key].image.clone();
            lab.tiles.reset_markers();
            lab.tiles.update_markers(key, vec![second], cx);
            assert!(Arc::ptr_eq(&image, &lab.tiles.cache[&key].image));
            assert_eq!(lab.marker_at(lab.camera.screen(village.at)), None);
            cx.notify();
        })
    });
    window.run_until_parked();
    let image = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let image = panel.read(cx).tiles.cache[&key].image.clone();
        assert!(window.has_image_atlas_entry(&image));
        panel.update(cx, |lab, cx| {
            let center = lab.camera.center;
            lab.close(cx);
            assert!(lab.tiles.get(&key).is_none());
            assert_eq!(lab.camera.center, center);
        });
        image
    });
    window.run_until_parked();
    assert!(!window.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.has_image_atlas_entry(&image)
    }));
    app.quit();
    Ok(())
}
