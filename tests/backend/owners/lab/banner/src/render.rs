// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let offset = (y * 20 + x) * 4;
    pixels[offset..offset + 4].try_into().unwrap()
}

#[test]
fn rendering_paints_the_base_then_layers_in_order() {
    let design = BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Red,
            },
            BannerLayer {
                pattern: BannerPattern::Base,
                color: DyeColor::White,
            },
        ],
    };
    let pixels = render_banner_pixels(&design);
    assert_eq!(pixels.len(), 20 * 40 * 4);
    // The white base layer covers everything, including the earlier border.
    assert_eq!(pixel(&pixels, 0, 0), [0xf9, 0xff, 0xfe, 255]);
    assert_eq!(pixel(&pixels, 10, 20), [0xf9, 0xff, 0xfe, 255]);

    let border_only = BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![BannerLayer {
            pattern: BannerPattern::Border,
            color: DyeColor::Red,
        }],
    };
    let pixels = render_banner_pixels(&border_only);
    assert_eq!(pixel(&pixels, 0, 0), [0xb0, 0x2e, 0x26, 255]);
    assert_eq!(pixel(&pixels, 10, 20), [0x3c, 0x44, 0xaa, 255]);

    let layer = render_layer_pixels(&design, 0);
    assert_eq!(pixel(&layer, 0, 0), [0xb0, 0x2e, 0x26, 255]);
    assert_eq!(pixel(&layer, 10, 20), [0x3c, 0x44, 0xaa, 255]);
    let missing = render_layer_pixels(&design, 9);
    assert_eq!(pixel(&missing, 10, 20), [0x3c, 0x44, 0xaa, 255]);
}
