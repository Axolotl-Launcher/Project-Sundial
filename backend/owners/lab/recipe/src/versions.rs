// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-version recipe capabilities, defaults and slot sets.

use axlauncher_lab_minecraft::{JavaVersionId, is_version_at_least};

use crate::model::{RecipeSlot, RecipeType};

/// Every recipe type in display order.
pub const ALL_RECIPE_TYPES: [RecipeType; 10] = [
    RecipeType::Crafting,
    RecipeType::Brewing,
    RecipeType::Smelting,
    RecipeType::Blasting,
    RecipeType::Smoking,
    RecipeType::CampfireCooking,
    RecipeType::Stonecutter,
    RecipeType::Smithing,
    RecipeType::SmithingTrim,
    RecipeType::SmithingTransform,
];

/// The smithing trim patterns offered by the pattern picker.
pub const TRIM_PATTERNS: [&str; 18] = [
    "coast",
    "sentry",
    "dune",
    "wild",
    "ward",
    "eye",
    "vex",
    "tide",
    "snout",
    "rib",
    "spire",
    "wayfinder",
    "shaper",
    "silence",
    "raiser",
    "host",
    "flow",
    "bolt",
];

/// Cooking time defaults before 26.3 halved blasting and smoking.
pub const DEFAULT_COOKING_TIME: [u32; 4] = [200, 100, 100, 100];

/// The earliest version that accepts each recipe type and, for smithing, its last.
fn type_range(recipe_type: RecipeType) -> (&'static str, Option<&'static str>) {
    match recipe_type {
        RecipeType::Crafting => ("1.12", None),
        RecipeType::Brewing => ("26.3", None),
        RecipeType::Smelting => ("1.13", None),
        RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking
        | RecipeType::Stonecutter => ("1.14", None),
        RecipeType::Smithing => ("1.16", Some("1.18")),
        RecipeType::SmithingTrim | RecipeType::SmithingTransform => ("1.19", None),
    }
}

/// Whether `version` can represent `recipe_type`.
pub fn is_recipe_type_available(version: JavaVersionId, recipe_type: RecipeType) -> bool {
    let (minimum, maximum) = type_range(recipe_type);
    if !is_version_at_least(version, minimum) {
        return false;
    }
    match maximum {
        Some(maximum) => version.as_str() == maximum || !is_version_at_least(version, maximum),
        None => true,
    }
}

/// Every recipe type available in `version`, in display order.
pub fn get_supported_recipe_types(version: JavaVersionId) -> Vec<RecipeType> {
    ALL_RECIPE_TYPES
        .into_iter()
        .filter(|recipe_type| is_recipe_type_available(version, *recipe_type))
        .collect()
}

/// Keeps a recipe type when the version supports it, otherwise the first supported type.
pub fn coerce_recipe_type_for_version(
    recipe_type: Option<RecipeType>,
    version: JavaVersionId,
) -> RecipeType {
    let supported = get_supported_recipe_types(version);
    if let Some(recipe_type) = recipe_type
        && supported.contains(&recipe_type)
    {
        return recipe_type;
    }
    supported.first().copied().unwrap_or(RecipeType::Crafting)
}

/// The `category` values each recipe type accepts, when the field exists.
pub fn get_recipe_category_options(recipe_type: RecipeType) -> Option<&'static [&'static str]> {
    match recipe_type {
        RecipeType::Crafting => Some(&["equipment", "building", "misc", "redstone"]),
        RecipeType::Smelting => Some(&["food", "blocks", "misc"]),
        RecipeType::Blasting => Some(&["blocks", "misc"]),
        RecipeType::Smoking | RecipeType::CampfireCooking => Some(&["food"]),
        _ => None,
    }
}

/// Whether the recipe type accepts a `category` field in `version`.
pub fn supports_recipe_category(version: JavaVersionId, recipe_type: RecipeType) -> bool {
    is_version_at_least(version, "1.19") && get_recipe_category_options(recipe_type).is_some()
}

/// Whether the recipe type accepts `show_notification` in `version`.
pub fn supports_show_notification(
    version: JavaVersionId,
    recipe_type: RecipeType,
    shapeless: bool,
) -> bool {
    if recipe_type == RecipeType::Crafting {
        return is_version_at_least(version, if shapeless { "26.1" } else { "1.19" });
    }
    is_version_at_least(version, "26.1")
        && matches!(
            recipe_type,
            RecipeType::Smelting
                | RecipeType::Blasting
                | RecipeType::Smoking
                | RecipeType::CampfireCooking
                | RecipeType::Stonecutter
                | RecipeType::SmithingTrim
                | RecipeType::SmithingTransform
        )
}

/// Whether `smithing_trim` accepts a `pattern` field in `version`.
pub fn supports_smithing_trim_pattern(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.21.5")
}

/// Whether item tags can be referenced in `version`.
pub fn supports_item_tags(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.13")
}

/// Whether custom tags can be defined in `version`.
pub fn supports_custom_tags(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.13")
}

/// Whether vanilla tags are listed for `version`.
pub fn supports_vanilla_tag_list(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.14")
}

/// The cooking appliances whose default time and units depend on the version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookingAppliance {
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
}

impl CookingAppliance {
    /// The appliance for a cooking recipe type.
    pub fn from_recipe_type(recipe_type: RecipeType) -> Option<Self> {
        match recipe_type {
            RecipeType::Smelting => Some(Self::Smelting),
            RecipeType::Blasting => Some(Self::Blasting),
            RecipeType::Smoking => Some(Self::Smoking),
            RecipeType::CampfireCooking => Some(Self::CampfireCooking),
            _ => None,
        }
    }

    /// The default cooking time in `version`.
    pub fn default_time(self, version: JavaVersionId) -> u32 {
        match self {
            Self::Blasting | Self::Smoking => processing_ticks(self.legacy_time(), version),
            _ => self.legacy_time(),
        }
    }

    fn legacy_time(self) -> u32 {
        match self {
            Self::Smelting => DEFAULT_COOKING_TIME[0],
            Self::Blasting => DEFAULT_COOKING_TIME[1],
            Self::Smoking => DEFAULT_COOKING_TIME[2],
            Self::CampfireCooking => DEFAULT_COOKING_TIME[3],
        }
    }
}

fn processing_ticks(legacy: u32, version: JavaVersionId) -> u32 {
    if is_version_at_least(version, "26.3") {
        legacy * 2
    } else {
        legacy
    }
}

/// The default cooking time for a cooking recipe type in `version`.
pub fn default_cooking_time(recipe_type: RecipeType, version: JavaVersionId) -> u32 {
    CookingAppliance::from_recipe_type(recipe_type)
        .map(|appliance| appliance.default_time(version))
        .unwrap_or(DEFAULT_COOKING_TIME[0])
}

/// Converts an explicit cooking time when the user switches versions.
///
/// Blasting and smoking times double in 26.3 because the stored value is the
/// total processing ticks; other recipe types keep their time unchanged.
pub fn convert_cooking_time(
    time: Option<u32>,
    recipe_type: RecipeType,
    from: JavaVersionId,
    to: JavaVersionId,
) -> Option<u32> {
    let time = time?;
    if !matches!(recipe_type, RecipeType::Blasting | RecipeType::Smoking) {
        return Some(time);
    }
    let from_multiplier = if is_version_at_least(from, "26.3") {
        2
    } else {
        1
    };
    let to_multiplier = if is_version_at_least(to, "26.3") {
        2
    } else {
        1
    };
    if from_multiplier == to_multiplier {
        return Some(time);
    }
    let ticks = time.div_ceil(from_multiplier).max(1);
    Some(ticks * to_multiplier)
}

/// The result slots each recipe type writes, if any.
pub fn result_slots_for_type(recipe_type: RecipeType) -> &'static [RecipeSlot] {
    match recipe_type {
        RecipeType::Crafting => &[RecipeSlot::CraftingResult],
        RecipeType::Brewing => &[RecipeSlot::BrewingResult],
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => &[RecipeSlot::CookingResult],
        RecipeType::Stonecutter => &[RecipeSlot::StonecutterResult],
        RecipeType::Smithing | RecipeType::SmithingTransform => &[RecipeSlot::SmithingResult],
        RecipeType::SmithingTrim => &[],
    }
}

/// The ingredient slots each recipe type reads.
pub fn slot_keys_for_type(recipe_type: RecipeType) -> &'static [RecipeSlot] {
    match recipe_type {
        RecipeType::Brewing => &[RecipeSlot::BrewingInput, RecipeSlot::BrewingReagent],
        RecipeType::Crafting => &[
            RecipeSlot::Crafting1,
            RecipeSlot::Crafting2,
            RecipeSlot::Crafting3,
            RecipeSlot::Crafting4,
            RecipeSlot::Crafting5,
            RecipeSlot::Crafting6,
            RecipeSlot::Crafting7,
            RecipeSlot::Crafting8,
            RecipeSlot::Crafting9,
        ],
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => &[RecipeSlot::CookingIngredient],
        RecipeType::Stonecutter => &[RecipeSlot::StonecutterIngredient],
        RecipeType::Smithing | RecipeType::SmithingTrim | RecipeType::SmithingTransform => &[
            RecipeSlot::SmithingTemplate,
            RecipeSlot::SmithingBase,
            RecipeSlot::SmithingAddition,
        ],
    }
}
