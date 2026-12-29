// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Composes a recipe preview PNG from its layout background and slot icons.

use std::fmt;

use image::{Rgba, RgbaImage, imageops};

use crate::layouts::{
    RECIPE_IMAGE_HEIGHT, RECIPE_IMAGE_WIDTH, get_recipe_layout, layout_target_slot,
};
use crate::model::{RecipeSlot, RecipeType};

/// The export scale of a preview image relative to the 696x292 layout.
pub const PREVIEW_EXPORT_SCALE: u32 = 4;

const DISABLED_OVERLAY: u8 = 148;
const DIGIT_ROWS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Why a preview could not be rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewError {
    Background,
    Encode(String),
}

impl fmt::Display for PreviewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Background => formatter.write_str("The preview background could not be decoded"),
            Self::Encode(detail) => {
                write!(formatter, "Unable to encode the preview image: {detail}")
            }
        }
    }
}

impl std::error::Error for PreviewError {}

/// One slot icon to draw on the preview.
pub struct PreviewSlot {
    pub slot: RecipeSlot,
    pub image: Option<RgbaImage>,
    pub count: Option<u32>,
}

fn disabled(recipe_type: RecipeType, slot: RecipeSlot) -> bool {
    recipe_type == RecipeType::Crafting
        && matches!(
            slot,
            RecipeSlot::Crafting3
                | RecipeSlot::Crafting6
                | RecipeSlot::Crafting7
                | RecipeSlot::Crafting8
                | RecipeSlot::Crafting9
        )
}

/// Renders the preview image at [`PREVIEW_EXPORT_SCALE`] for a recipe layout.
pub fn render_preview(
    recipe_type: RecipeType,
    two_by_two: bool,
    slots: &[PreviewSlot],
) -> Result<RgbaImage, PreviewError> {
    let layout = get_recipe_layout(recipe_type);
    let background = image::load_from_memory(layout.image)
        .map_err(|_| PreviewError::Background)?
        .into_rgba8();
    let width = RECIPE_IMAGE_WIDTH * PREVIEW_EXPORT_SCALE;
    let height = RECIPE_IMAGE_HEIGHT * PREVIEW_EXPORT_SCALE;
    let scale = PREVIEW_EXPORT_SCALE as f32;
    let mut canvas = imageops::resize(&background, width, height, imageops::FilterType::Nearest);
    for (layout_slot, slot_box) in layout.slots {
        let target = layout_target_slot(recipe_type, *layout_slot);
        let rect = (
            (slot_box.x1 * scale).round() as i64,
            (slot_box.y1 * scale).round() as i64,
            (slot_box.x2 * scale).round() as i64,
            (slot_box.y2 * scale).round() as i64,
        );
        if two_by_two && disabled(recipe_type, target) {
            darken(&mut canvas, rect);
            continue;
        }
        let Some(entry) = slots.iter().find(|entry| entry.slot == target) else {
            continue;
        };
        let side = (rect.2 - rect.0).min(rect.3 - rect.1).max(1) as u32;
        let origin = (
            (rect.0 + rect.2 - side as i64) / 2,
            (rect.1 + rect.3 - side as i64) / 2,
        );
        if let Some(image) = &entry.image {
            let resized = imageops::resize(image, side, side, imageops::FilterType::Nearest);
            imageops::replace(&mut canvas, &resized, origin.0.max(0), origin.1.max(0));
        }
        if let Some(count) = entry.count.filter(|count| *count > 1) {
            draw_count(&mut canvas, count, side, origin.0, origin.1);
        }
    }
    Ok(canvas)
}

fn darken(canvas: &mut RgbaImage, rect: (i64, i64, i64, i64)) {
    for y in rect.1.max(0)..rect.3.min(canvas.height() as i64) {
        for x in rect.0.max(0)..rect.2.min(canvas.width() as i64) {
            let pixel = canvas.get_pixel_mut(x as u32, y as u32);
            pixel.0[0] = pixel.0[0].saturating_sub(DISABLED_OVERLAY / 2);
            pixel.0[1] = pixel.0[1].saturating_sub(DISABLED_OVERLAY / 2);
            pixel.0[2] = pixel.0[2].saturating_sub(DISABLED_OVERLAY / 2);
        }
    }
}

fn draw_count(canvas: &mut RgbaImage, count: u32, icon_side: u32, icon_x: i64, icon_y: i64) {
    let text = count.to_string();
    let pixel = ((icon_side as f32 * 0.32 / 7.).round() as u32).max(1);
    let glyph_width = 4 * pixel;
    let glyph_height = 5 * pixel;
    let inset = (icon_side / 50).max(2) as i64;
    let total = glyph_width * text.len() as u32;
    let start_x = icon_x + icon_side as i64 - inset - total as i64;
    let start_y = icon_y + icon_side as i64 - inset - glyph_height as i64;
    for (index, digit) in text.chars().filter_map(|c| c.to_digit(10)).enumerate() {
        let origin_x = start_x + (index as u32 * glyph_width) as i64;
        paint_digit(canvas, digit as usize, origin_x, start_y, pixel, true);
        paint_digit(canvas, digit as usize, origin_x, start_y, pixel, false);
    }
}

fn paint_digit(
    canvas: &mut RgbaImage,
    digit: usize,
    origin_x: i64,
    origin_y: i64,
    pixel: u32,
    shadow: bool,
) {
    let offset = if shadow { i64::from(pixel) } else { 0 };
    let color = if shadow {
        Rgba([0, 0, 0, 255])
    } else {
        Rgba([255, 255, 255, 255])
    };
    let cells = DIGIT_ROWS[digit]
        .iter()
        .enumerate()
        .flat_map(|(row, bits)| (0..3u32).map(move |column| (row, *bits, column)));
    for (row, bits, column) in cells {
        if bits & (1 << (2 - column)) == 0 {
            continue;
        }
        let x = origin_x + offset + i64::from(column * pixel);
        let y = origin_y + offset + i64::from(row as u32 * pixel);
        paint_glyph_cell(canvas, x, y, pixel, color);
    }
}

fn paint_glyph_cell(canvas: &mut RgbaImage, x: i64, y: i64, pixel: u32, color: Rgba<u8>) {
    let width = i64::from(canvas.width());
    let height = i64::from(canvas.height());
    let columns = x.max(0)..(x + i64::from(pixel)).min(width);
    let rows = y.max(0)..(y + i64::from(pixel)).min(height);
    for py in rows {
        for px in columns.clone() {
            canvas.put_pixel(px as u32, py as u32, color);
        }
    }
}

/// Encodes a preview image as PNG bytes.
pub fn encode_preview_png(image: &RgbaImage) -> Result<Vec<u8>, PreviewError> {
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|error| PreviewError::Encode(error.to_string()))?;
    Ok(bytes)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/preview.rs"]
mod tests;
