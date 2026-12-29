// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preview background images and slot boxes, copied from the first-generation generator.

use crate::model::{RecipeSlot, RecipeType};

/// Width of every preview background in pixels.
pub const RECIPE_IMAGE_WIDTH: u32 = 696;
/// Height of every preview background in pixels.
pub const RECIPE_IMAGE_HEIGHT: u32 = 292;

/// A slot's rectangle inside the preview background, in background pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl SlotBox {
    const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// Width of the box in background pixels.
    pub fn width(&self) -> f32 {
        self.x2 - self.x1
    }

    /// Height of the box in background pixels.
    pub fn height(&self) -> f32 {
        self.y2 - self.y1
    }

    /// The shorter side of the box.
    pub fn side(&self) -> f32 {
        self.width().min(self.height())
    }
}

/// A recipe preview layout: background image and the slot box for each position.
#[derive(Clone, Copy, Debug)]
pub struct RecipeLayout {
    pub recipe_type: RecipeType,
    pub image: &'static [u8],
    pub slots: &'static [(RecipeSlot, SlotBox)],
}

const BREWING_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (
        RecipeSlot::BrewingInput,
        SlotBox::new(102., 116., 166., 180.),
    ),
    (
        RecipeSlot::BrewingReagent,
        SlotBox::new(286., 116., 350., 180.),
    ),
    (
        RecipeSlot::BrewingResult,
        SlotBox::new(514., 104., 602., 192.),
    ),
];

const CAMPFIRE_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (
        RecipeSlot::CookingIngredient,
        SlotBox::new(142., 132., 203., 195.),
    ),
    (
        RecipeSlot::CookingResult,
        SlotBox::new(512., 132., 575., 195.),
    ),
];

const CRAFTING_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (RecipeSlot::Crafting1, SlotBox::new(117., 64., 181., 128.)),
    (RecipeSlot::Crafting2, SlotBox::new(188., 64., 252., 128.)),
    (RecipeSlot::Crafting3, SlotBox::new(259., 64., 323., 128.)),
    (RecipeSlot::Crafting4, SlotBox::new(117., 135., 181., 199.)),
    (RecipeSlot::Crafting5, SlotBox::new(188., 135., 252., 199.)),
    (RecipeSlot::Crafting6, SlotBox::new(259., 135., 323., 199.)),
    (RecipeSlot::Crafting7, SlotBox::new(117., 206., 181., 270.)),
    (RecipeSlot::Crafting8, SlotBox::new(188., 206., 252., 270.)),
    (RecipeSlot::Crafting9, SlotBox::new(259., 206., 323., 270.)),
    (
        RecipeSlot::CraftingResult,
        SlotBox::new(476., 121., 571., 215.),
    ),
];

const STONECUTTER_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (
        RecipeSlot::StonecutterIngredient,
        SlotBox::new(76., 129., 139., 191.),
    ),
    (
        RecipeSlot::StonecutterResult,
        SlotBox::new(552., 112., 647., 207.),
    ),
];

const SMELTING_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (
        RecipeSlot::CookingIngredient,
        SlotBox::new(220., 64., 283., 127.),
    ),
    (
        RecipeSlot::CookingResult,
        SlotBox::new(444., 120., 539., 215.),
    ),
];

const SMITHING_SLOTS: &[(RecipeSlot, SlotBox)] = &[
    (
        RecipeSlot::SmithingTemplate,
        SlotBox::new(28., 188., 92., 252.),
    ),
    (
        RecipeSlot::SmithingBase,
        SlotBox::new(99., 188., 163., 252.),
    ),
    (
        RecipeSlot::SmithingAddition,
        SlotBox::new(170., 188., 234., 252.),
    ),
    (
        RecipeSlot::SmithingResult,
        SlotBox::new(388., 188., 451., 251.),
    ),
];

const BREWING_IMAGE: &[u8] = include_bytes!("../assets/brewing.png");
const CAMPFIRE_IMAGE: &[u8] = include_bytes!("../assets/campfire.png");
const CRAFTING_IMAGE: &[u8] = include_bytes!("../assets/crafting.png");
const SMELTING_IMAGE: &[u8] = include_bytes!("../assets/smelting.png");
const SMITHING_IMAGE: &[u8] = include_bytes!("../assets/smithing.png");
const STONECUTTER_IMAGE: &[u8] = include_bytes!("../assets/stonecutter.png");

fn layout(
    recipe_type: RecipeType,
    image: &'static [u8],
    slots: &'static [(RecipeSlot, SlotBox)],
) -> RecipeLayout {
    RecipeLayout {
        recipe_type,
        image,
        slots,
    }
}

/// The layout for a recipe type.
pub fn get_recipe_layout(recipe_type: RecipeType) -> RecipeLayout {
    match recipe_type {
        RecipeType::Brewing => layout(RecipeType::Brewing, BREWING_IMAGE, BREWING_SLOTS),
        RecipeType::CampfireCooking => {
            layout(RecipeType::CampfireCooking, CAMPFIRE_IMAGE, CAMPFIRE_SLOTS)
        }
        RecipeType::Crafting => layout(RecipeType::Crafting, CRAFTING_IMAGE, CRAFTING_SLOTS),
        RecipeType::Stonecutter => layout(
            RecipeType::Stonecutter,
            STONECUTTER_IMAGE,
            STONECUTTER_SLOTS,
        ),
        RecipeType::Smelting => layout(RecipeType::Smelting, SMELTING_IMAGE, SMELTING_SLOTS),
        RecipeType::Blasting => layout(RecipeType::Blasting, SMELTING_IMAGE, SMELTING_SLOTS),
        RecipeType::Smoking => layout(RecipeType::Smoking, SMELTING_IMAGE, SMELTING_SLOTS),
        RecipeType::Smithing => layout(RecipeType::Smithing, SMITHING_IMAGE, SMITHING_SLOTS),
        RecipeType::SmithingTrim => {
            layout(RecipeType::SmithingTrim, SMITHING_IMAGE, SMITHING_SLOTS)
        }
        RecipeType::SmithingTransform => layout(
            RecipeType::SmithingTransform,
            SMITHING_IMAGE,
            SMITHING_SLOTS,
        ),
    }
}

/// The recipe slot a layout box edits; trim layouts draw the base item in the result box.
pub fn layout_target_slot(recipe_type: RecipeType, layout_slot: RecipeSlot) -> RecipeSlot {
    if recipe_type == RecipeType::SmithingTrim && layout_slot == RecipeSlot::SmithingResult {
        RecipeSlot::SmithingBase
    } else {
        layout_slot
    }
}

/// The layout slot whose box contains a point in background pixels.
pub fn hit_slot(recipe_type: RecipeType, x: f32, y: f32) -> Option<RecipeSlot> {
    let layout = get_recipe_layout(recipe_type);
    layout
        .slots
        .iter()
        .find(|(_, slot_box)| {
            x >= slot_box.x1 && x <= slot_box.x2 && y >= slot_box.y1 && y <= slot_box.y2
        })
        .map(|(slot, _)| *slot)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/layouts.rs"]
mod tests;
