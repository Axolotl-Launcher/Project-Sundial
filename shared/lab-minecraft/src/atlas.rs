// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use image::{RgbaImage, imageops};

pub const TEXTURE_ATLAS_WIDTH: u32 = 2_048;
pub const TEXTURE_ATLAS_HEIGHT: u32 = 1_440;

pub type AtlasLayout = HashMap<String, [f64; 4]>;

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
