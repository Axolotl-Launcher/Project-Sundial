// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::layouts::{RECIPE_IMAGE_HEIGHT, RECIPE_IMAGE_WIDTH};

fn icon() -> RgbaImage {
    RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 255]))
}

#[test]
fn preview_keeps_the_scaled_layout_size() {
    let image = render_preview(RecipeType::Crafting, false, &[]).unwrap();
    assert_eq!(image.width(), RECIPE_IMAGE_WIDTH * PREVIEW_EXPORT_SCALE);
    assert_eq!(image.height(), RECIPE_IMAGE_HEIGHT * PREVIEW_EXPORT_SCALE);
}

#[test]
fn preview_draws_slot_icons_into_their_boxes() {
    let empty = render_preview(RecipeType::Crafting, false, &[]).unwrap();
    let slots = [PreviewSlot {
        slot: RecipeSlot::Crafting1,
        image: Some(icon()),
        count: None,
    }];
    let filled = render_preview(RecipeType::Crafting, false, &slots).unwrap();
    assert_ne!(empty.as_raw(), filled.as_raw());
    let box_pixel = filled.get_pixel(140 * PREVIEW_EXPORT_SCALE, 90 * PREVIEW_EXPORT_SCALE);
    assert_eq!(box_pixel.0, [255, 0, 0, 255]);
}

#[test]
fn two_by_two_previews_darken_disabled_cells() {
    let slots = [PreviewSlot {
        slot: RecipeSlot::Crafting3,
        image: Some(icon()),
        count: None,
    }];
    let wide = render_preview(RecipeType::Crafting, false, &slots).unwrap();
    let small = render_preview(RecipeType::Crafting, true, &slots).unwrap();
    assert_ne!(wide.as_raw(), small.as_raw());
}

#[test]
fn counts_and_png_encoding_work() {
    let slots = [PreviewSlot {
        slot: RecipeSlot::CraftingResult,
        image: Some(icon()),
        count: Some(16),
    }];
    let image = render_preview(RecipeType::Crafting, false, &slots).unwrap();
    let bytes = encode_preview_png(&image).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
}
