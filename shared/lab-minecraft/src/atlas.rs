// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Texture atlas layout and item icon cropping.

use std::collections::HashMap;

use image::{RgbaImage, imageops};

/// The dimensions of the bundled item texture atlas in pixels.
pub const TEXTURE_ATLAS_WIDTH: u32 = 2_048;
pub const TEXTURE_ATLAS_HEIGHT: u32 = 1_440;

/// Atlas rectangles keyed by the texture file name stored in item manifests.
pub type AtlasLayout = HashMap<String, [f64; 4]>;

/// Crops a `[x, y, width, height]` atlas rectangle, rejecting empty, negative or out-of-bounds regions.
pub fn crop(atlas: &RgbaImage, rect: [f64; 4]) -> Option<RgbaImage> {
    if rect.iter().any(|value| !value.is_finite() || *value < 0.) {
        return None;
    }
    let [x, y, width, height] = rect.map(|value| value.round() as u32);
    let right = x.checked_add(width)?;
    let bottom = y.checked_add(height)?;
    let fits = right <= atlas.width() && bottom <= atlas.height() && width > 0 && height > 0;
    fits.then(|| imageops::crop_imm(atlas, x, y, width, height).to_image())
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/atlas.rs"]
mod tests;
