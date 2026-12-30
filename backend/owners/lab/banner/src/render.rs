// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Front-face compositing that mirrors how the game layers banner patterns.

use crate::design::{BannerDesign, BannerLayer};
use crate::masks::{MASK_LEN, pattern_mask};

/// Renders the front face into RGBA pixels, row-major, 20 × 40 texels.
///
/// The base color fills the face and every pattern layer is tinted with its
/// dye color and painted over the result with its mask alpha.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn render_banner_pixels(design: &BannerDesign) -> Vec<u8> {
    let mut pixels = vec![0_u8; MASK_LEN * 4];
    let [red, green, blue] = design.base_color.rgb();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = [red, green, blue, 255];
    }
    for layer in &design.layers {
        apply_layer(&mut pixels, layer);
    }
    pixels
}

fn apply_layer(pixels: &mut [u8], layer: &BannerLayer) {
    let color = layer.color.rgb();
    let mask = pattern_mask(layer.pattern);
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let coverage = mask.map_or(255, |alpha| alpha[index]) as f32 / 255.;
        blend_pixel(pixel, color, coverage);
    }
}

fn blend_pixel(pixel: &mut [u8; 4], color: [u8; 3], coverage: f32) {
    if coverage <= 0. {
        return;
    }
    if coverage >= 1. {
        *pixel = [color[0], color[1], color[2], 255];
        return;
    }
    let remaining = 1. - coverage;
    for channel in 0..3 {
        pixel[channel] =
            (color[channel] as f32 * coverage + pixel[channel] as f32 * remaining) as u8;
    }
    pixel[3] = 255;
}

/// Pixels of a single layer painted over the base color, used for layer cards.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn render_layer_pixels(design: &BannerDesign, layer_index: usize) -> Vec<u8> {
    let single = BannerDesign {
        base_color: design.base_color,
        layers: design
            .layers
            .get(layer_index)
            .copied()
            .into_iter()
            .collect(),
    };
    render_banner_pixels(&single)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/render.rs"]
mod tests;
