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

#[cfg(feature = "gpu-tests")]
#[test]
fn retained_player_matches_software_after_turning_and_changing_equipment() {
    use super::super::{
        armor::Piece,
        model::{self, Equipment},
        texture::Skin,
    };
    use std::sync::Arc;
    assert!(axlauncher_render::Viewport::initialize_for_test());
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

#[cfg(feature = "gpu-tests")]
#[test]
fn solid_hat_keeps_each_atlas_face_visible_at_every_seam() {
    use super::super::{model::Equipment, retained::Preview, texture::Skin};
    use std::sync::Arc;
    assert!(axlauncher_render::Viewport::initialize_for_test());
    let head = Block {
        center: [0., 4., 0.],
        size: [8.; 3],
        pivot: [0., 8., 0.],
        tilt: 0.,
        roll: 0.,
    };
    let mut image = RgbaImage::new(64, 64);
    for (side, (_, [u, v, w, h], _)) in faces(head.size, [32, 0], false).into_iter().enumerate() {
        let color = Rgba([20 + side as u8 * 40, 80, 160, 255]);
        for (x, y) in (u..u + w).flat_map(|x| (v..v + h).map(move |y| (x, y))) {
            image.put_pixel(x, y, color);
        }
    }
    let mut skin = Skin::preset("Steve", false);
    skin.pixels = image;
    let skin = Arc::new(skin);
    let gear = Arc::new(Equipment::default());
    let mut preview = Preview::default();
    for (yaw, pitch) in [-2.6, -0.6, 0.6, 2.6]
        .into_iter()
        .flat_map(|yaw| [-0.35, 0.35].map(|pitch| (yaw, pitch)))
    {
        let orbit = Orbit { yaw, pitch };
        let hat = preview.draw(&skin, &gear, orbit, 0.).unwrap();
        let mut expected = Surface::supersampled(orbit);
        expected.draw(&head, &skin.pixels, [32, 0], 0.72, false);
        let reference = expected.finish();
        let errors = hat
            .pixels()
            .zip(reference.pixels())
            .filter(|(a, b)| a[2].abs_diff(b[0]) > 12)
            .count();
        assert!(
            errors < 100,
            "{errors} seam pixels at yaw {yaw}, pitch {pitch}"
        );
    }
}

#[test]
fn box_faces_keep_vanilla_uv_strips_aligned() {
    let rect = |indices: [usize; 3]| {
        faces([10., 20., 2.], [22, 0], false)
            .into_iter()
            .find(|(corners, _, _)| *corners == indices)
            .map(|(_, rect, _)| rect)
    };
    assert_eq!(rect([0, 4, 2]), Some([22, 2, 2, 20]));
    assert_eq!(rect([5, 1, 7]), Some([34, 2, 2, 20]));
    assert_eq!(rect([0, 1, 4]), Some([24, 0, 10, 2]));
    // Vanilla lays out the +Y strip with its V axis reversed, while keeping
    // the outward +Y winding so its lighting matches the other bottom faces.
    let bottom = faces([10., 20., 2.], [22, 0], false)
        .into_iter()
        .find(|(corners, _, _)| *corners == [6, 7, 2])
        .expect("bottom face");
    assert_eq!(bottom.1, [34, 0, 10, 2]);
    assert!(bottom.2);
    let block = Block {
        center: [0.; 3],
        size: [10., 20., 2.],
        pivot: [0.; 3],
        tilt: 0.,
        roll: 0.,
    };
    let corners: [Point; 8] = std::array::from_fn(|index| block.corner(index, 0.));
    let [origin, right, down] = bottom.0.map(|index| corners[index]);
    let horizontal: Point = std::array::from_fn(|axis| right[axis] - origin[axis]);
    let vertical: Point = std::array::from_fn(|axis| down[axis] - origin[axis]);
    let normal = [
        horizontal[1] * vertical[2] - horizontal[2] * vertical[1],
        horizontal[2] * vertical[0] - horizontal[0] * vertical[2],
        horizontal[0] * vertical[1] - horizontal[1] * vertical[0],
    ];
    assert!(normal[1] > 0., "bottom face normal must point outward");
}

#[test]
fn bottom_faces_use_downward_lighting() {
    let mut surface = Surface::new(
        Orbit {
            yaw: 0.,
            pitch: -0.8,
        },
        512,
    );
    let block = Block {
        center: [0., 16., 0.],
        size: [8.; 3],
        pivot: [0.; 3],
        tilt: 0.,
        roll: 0.,
    };
    let atlas = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
    surface.draw(&block, &atlas, [0, 0], 0., false);
    let result = surface.finish();
    // At this orbit the outward +Y underside shades to 192; reversing the
    // normal would instead produce 176 (the inverted, top-face shade).
    let shades: std::collections::BTreeSet<u8> =
        result.pixels().filter(|p| p[3] > 0).map(|p| p[0]).collect();
    assert!(shades.contains(&192), "{shades:?}");
    assert!(!shades.contains(&176), "{shades:?}");
}
