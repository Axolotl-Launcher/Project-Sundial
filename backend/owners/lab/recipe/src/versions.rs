// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_lab_minecraft::{JavaVersionId, is_version_at_least};

use crate::model::{BrewingState, RecipeSlot, RecipeType};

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

pub const DEFAULT_COOKING_TIME: [u32; 4] = [200, 100, 100, 100];

fn type_range(recipe_type: RecipeType) -> (&'static str, Option<&'static str>) {
    match recipe_type {
        RecipeType::Crafting => ("1.12", None),
        RecipeType::Brewing => ("26.3", None),
        RecipeType::Smelting => ("1.13", None),
        RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking
        | RecipeType::Stonecutter => ("1.14", None),
        RecipeType::Smithing => ("1.16", Some("1.19")),
        RecipeType::SmithingTrim | RecipeType::SmithingTransform => ("1.20", None),
    }
}

// no-trace: static version capability lookup and conversion.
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

// no-trace: static version capability lookup and conversion.
pub fn get_supported_recipe_types(version: JavaVersionId) -> Vec<RecipeType> {
    ALL_RECIPE_TYPES
        .into_iter()
        .filter(|recipe_type| is_recipe_type_available(version, *recipe_type))
        .collect()
}

// no-trace: static version capability lookup and conversion.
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

// no-trace: static version capability lookup and conversion.
pub fn get_recipe_category_options(recipe_type: RecipeType) -> Option<&'static [&'static str]> {
    match recipe_type {
        RecipeType::Crafting => Some(&["equipment", "building", "misc", "redstone"]),
        RecipeType::Smelting => Some(&["food", "blocks", "misc"]),
        RecipeType::Blasting => Some(&["blocks", "misc"]),
        RecipeType::Smoking | RecipeType::CampfireCooking => Some(&["food"]),
        _ => None,
    }
}

// no-trace: static version capability lookup and conversion.
pub fn supports_recipe_category(version: JavaVersionId, recipe_type: RecipeType) -> bool {
    is_version_at_least(version, "1.20") && get_recipe_category_options(recipe_type).is_some()
}

// no-trace: static version capability lookup and conversion.
pub fn supports_show_notification(
    version: JavaVersionId,
    recipe_type: RecipeType,
    shapeless: bool,
) -> bool {
    if recipe_type == RecipeType::Crafting {
        return is_version_at_least(version, if shapeless { "26.1" } else { "1.20" });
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

// no-trace: static version capability lookup and conversion.
pub fn supports_recipe_group(version: JavaVersionId, recipe_type: RecipeType) -> bool {
    match recipe_type {
        RecipeType::Crafting
        | RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => true,
        RecipeType::Stonecutter => !is_version_at_least(version, "26.1"),
        RecipeType::Brewing
        | RecipeType::Smithing
        | RecipeType::SmithingTrim
        | RecipeType::SmithingTransform => false,
    }
}

// no-trace: static version capability lookup and conversion.
pub fn supports_smithing_trim_pattern(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.21.5")
}

// no-trace: static version capability lookup and conversion.
pub fn supports_item_tags(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.13")
}

// no-trace: static version capability lookup and conversion.
pub fn supports_custom_tags(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.13")
}

// no-trace: static version capability lookup and conversion.
pub fn supports_vanilla_tag_list(version: JavaVersionId) -> bool {
    is_version_at_least(version, "1.14")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookingAppliance {
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
}

impl CookingAppliance {
    // no-trace: static version capability lookup and conversion.
    pub fn from_recipe_type(recipe_type: RecipeType) -> Option<Self> {
        match recipe_type {
            RecipeType::Smelting => Some(Self::Smelting),
            RecipeType::Blasting => Some(Self::Blasting),
            RecipeType::Smoking => Some(Self::Smoking),
            RecipeType::CampfireCooking => Some(Self::CampfireCooking),
            _ => None,
        }
    }

    // no-trace: static version capability lookup and conversion.
    pub fn default_time(self, version: JavaVersionId) -> u32 {
        let ticks = match self {
            Self::Smelting => DEFAULT_COOKING_TIME[0],
            Self::Blasting => DEFAULT_COOKING_TIME[1],
            Self::Smoking => DEFAULT_COOKING_TIME[2],
            Self::CampfireCooking => DEFAULT_COOKING_TIME[3],
        };
        ticks * self.time_scale(version)
    }

    fn time_scale(self, version: JavaVersionId) -> u32 {
        if matches!(self, Self::Blasting | Self::Smoking) && is_version_at_least(version, "26.3") {
            2
        } else {
            1
        }
    }
}

// no-trace: static version capability lookup and conversion.
pub fn default_cooking_time(recipe_type: RecipeType, version: JavaVersionId) -> u32 {
    CookingAppliance::from_recipe_type(recipe_type)
        .map(|appliance| appliance.default_time(version))
        .unwrap_or(DEFAULT_COOKING_TIME[0])
}

// no-trace: static version capability lookup and conversion.
pub fn convert_cooking_time(
    time: Option<u32>,
    recipe_type: RecipeType,
    from: JavaVersionId,
    to: JavaVersionId,
) -> Option<u32> {
    let time = time?;
    let Some(appliance) = CookingAppliance::from_recipe_type(recipe_type) else {
        return Some(time);
    };
    let from_multiplier = appliance.time_scale(from);
    let to_multiplier = appliance.time_scale(to);
    if from_multiplier == to_multiplier {
        return Some(time);
    }
    let ticks = time.div_ceil(from_multiplier).max(1);
    Some(ticks.saturating_mul(to_multiplier))
}

// no-trace: static version capability lookup and conversion.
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

// no-trace: static version capability lookup and conversion.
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

// no-trace: pure lookup for the selected Java recipe version.
pub fn is_potion_available(version: JavaVersionId, id: &str) -> bool {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    !matches!(path, "freezing" | "long_freezing") || is_version_at_least(version, "26.4")
}

// no-trace: in-memory validation of the three potion choices for the selected version.
pub(crate) fn supports_brewing_options(version: JavaVersionId, options: &BrewingState) -> bool {
    [
        &options.input_potion,
        &options.reagent_potion,
        &options.output_potion,
    ]
    .into_iter()
    .all(|id| is_potion_available(version, id))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/versions.rs"]
mod tests;
