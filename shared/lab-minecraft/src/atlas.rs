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

/// Crops a `[x, y, width, height]` atlas rectangle, rejecting empty or out-of-bounds regions.
pub fn crop(atlas: &RgbaImage, rect: [f64; 4]) -> Option<RgbaImage> {
    let [x, y, width, height] = rect.map(|value| value.max(0.).round() as u32);
    let fits =
        x + width <= atlas.width() && y + height <= atlas.height() && width > 0 && height > 0;
    fits.then(|| imageops::crop_imm(atlas, x, y, width, height).to_image())
}
