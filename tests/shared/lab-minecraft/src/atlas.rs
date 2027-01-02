// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn atlas() -> RgbaImage {
    RgbaImage::from_fn(8, 8, |x, y| image::Rgba([x as u8, y as u8, 0, 255]))
}

#[test]
fn valid_rectangles_crop_the_requested_region() {
    let atlas = atlas();
    let pixels = crop(&atlas, [2., 3., 4., 2.]).expect("in-bounds rectangle");
    assert_eq!((pixels.width(), pixels.height()), (4, 2));
    assert_eq!(pixels.get_pixel(0, 0), atlas.get_pixel(2, 3));
    assert_eq!(pixels.get_pixel(3, 1), atlas.get_pixel(5, 4));
}

#[test]
fn overflowing_or_non_finite_rectangles_are_rejected() {
    let atlas = atlas();
    assert!(crop(&atlas, [f64::MAX, 0., f64::MAX, 1.]).is_none());
    assert!(crop(&atlas, [0., f64::MAX, 1., f64::MAX]).is_none());
    assert!(crop(&atlas, [0., 0., f64::NAN, 1.]).is_none());
    assert!(crop(&atlas, [f64::INFINITY, 0., 1., 1.]).is_none());
    assert!(crop(&atlas, [7., 7., 2., 2.]).is_none());
    assert!(crop(&atlas, [0., 0., 0., 1.]).is_none());
}

#[test]
fn negative_rectangles_are_rejected_instead_of_clamped() {
    let atlas = atlas();
    assert!(crop(&atlas, [-1., 0., 2., 2.]).is_none());
    assert!(crop(&atlas, [0., -1., 2., 2.]).is_none());
    assert!(crop(&atlas, [0., 0., -2., 2.]).is_none());
    assert!(crop(&atlas, [0., 0., 2., -2.]).is_none());
}
