// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_single_hat_texel_has_visible_sides_on_legacy_and_modern_skins() {
    let head = Block {
        center: [0., 4., 0.],
        size: [8.; 3],
        pivot: [0.; 3],
        tilt: 0.,
        roll: 0.,
    };
    for height in [32, 64] {
        let mut image = RgbaImage::new(64, height);
        image.put_pixel(43, 11, Rgba([255, 0, 0, 255]));
        let mut surface = Surface::new(
            Orbit {
                yaw: std::f32::consts::FRAC_PI_2,
                pitch: 0.,
            },
            512,
        );
        draw_overlay(&mut surface, &head, &image, [32, 0]);
        let visible = surface.pixels.pixels().filter(|p| p[0] > 0).count();
        assert!((200..=290).contains(&visible), "{visible}");
    }
}

#[test]
fn silhouette_is_smoothed_but_interior_texels_stay_sharp() {
    let mut surface = Surface::supersampled(Orbit {
        pitch: 0.,
        ..Orbit::default()
    });
    let block = Block {
        center: [0., 16., 0.],
        size: [2., 2., 2.],
        pivot: [0., 16., 0.],
        tilt: 0.,
        roll: 0.23,
    };
    let atlas = RgbaImage::from_fn(8, 4, |x, _| {
        if x % 2 == 0 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 255, 0, 255])
        }
    });
    surface.draw(&block, &atlas, [0, 0], 0., false);
    let result = surface.finish();
    assert!(result.pixels().any(|p| (1..255).contains(&p[3])));
    assert_eq!(result.dimensions(), (384, 512));
    assert!(result.pixels().any(|p| p[0] > 0 && p[1] > 0));
    for x in [187, 188, 195, 196] {
        let pixel = result.get_pixel(x, 256);
        assert_eq!(pixel[3], 255);
        assert!(pixel[0] == 0 || pixel[1] == 0);
    }
}

#[test]
fn ground_shadow_fades_out_and_disappears_from_below() {
    let ground = Surface::new(Orbit::default(), 512).finish();
    let opacity = |x| ground.get_pixel(x, 476)[3];
    assert!(opacity(192) > opacity(260) && opacity(260) > 0);
    assert_eq!(opacity(315), 0);
    let underside = Surface::new(
        Orbit {
            pitch: -0.4,
            ..Orbit::default()
        },
        512,
    )
    .finish();
    assert!(underside.pixels().all(|p| p[3] == 0));
}

#[test]
fn retained_player_matches_software_after_turning_and_changing_equipment() {
    use super::super::{
        armor::Piece,
        model::{self, Equipment},
        texture::Skin,
    };
    use std::sync::Arc;
    if !axlauncher_render::Viewport::initialize_on_worker() {
        return;
    }
    let mut preview = super::super::retained::Preview::default();
    let skin = Arc::new(Skin::preset("Alex", true));
    let mut gear = Arc::new(Equipment::default());
    for turn in 0..4 {
        if turn == 2 {
            let next = Arc::make_mut(&mut gear);
            next.elytra = true;
            next.equip(
                1,
                Piece {
                    material: Some("diamond"),
                    pattern: Some("silence"),
                    inlay: "gold",
                },
            );
        }
        let time = turn as f32;
        let orbit = Orbit {
            yaw: time,
            ..Orbit::default()
        };
        let gpu = preview.draw(&skin, &gear, orbit, time).unwrap();
        let cpu = model::render(&skin, &gear, orbit, time);
        let mismatch = cpu
            .pixels()
            .zip(gpu.pixels())
            .filter(|(cpu, gpu)| {
                let [red, green, blue, alpha] = cpu.0;
                [blue, green, red, alpha]
                    .into_iter()
                    .zip(gpu.0)
                    .any(|(a, b)| a.abs_diff(b) > 12)
            })
            .count();
        assert!(mismatch < 4000, "{mismatch} pixels differ at turn {turn}");
    }
}
