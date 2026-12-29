// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Background loading of version resources, palette entries and icon textures.

use super::*;

/// Everything a version load resolves for the tool.
pub(super) type LoadedResources = (
    Arc<LoadedVersionResources>,
    HashMap<String, image::RgbaImage>,
    Vec<PaletteItem>,
    Vec<String>,
    HashMap<String, String>,
    Vec<PotionItem>,
);

/// The recipe type translation key.
pub(super) fn type_key(recipe_type: RecipeType) -> &'static str {
    match recipe_type {
        RecipeType::Brewing => "recipe-generator.type.brewing",
        RecipeType::Crafting => "recipe-generator.type.crafting",
        RecipeType::Smelting => "recipe-generator.type.smelting",
        RecipeType::Blasting => "recipe-generator.type.blasting",
        RecipeType::Smoking => "recipe-generator.type.smoking",
        RecipeType::CampfireCooking => "recipe-generator.type.campfire-cooking",
        RecipeType::Stonecutter => "recipe-generator.type.stonecutter",
        RecipeType::Smithing => "recipe-generator.type.smithing",
        RecipeType::SmithingTrim => "recipe-generator.type.smithing-trim",
        RecipeType::SmithingTransform => "recipe-generator.type.smithing-transform",
    }
}

pub(super) fn category_key(category: &str) -> &'static str {
    match category {
        "food" => "recipe-generator.category.food",
        "blocks" => "recipe-generator.category.blocks",
        "misc" => "recipe-generator.category.misc",
        "equipment" => "recipe-generator.category.equipment",
        "building" => "recipe-generator.category.building",
        "redstone" => "recipe-generator.category.redstone",
        _ => "recipe-generator.category.none",
    }
}

pub(super) fn type_options(version: JavaVersionId, cx: &App) -> Vec<OptionLabel<RecipeType>> {
    get_supported_recipe_types(version)
        .into_iter()
        .map(|recipe_type| {
            OptionLabel::new(recipe_type, RecipeGenerator::type_label(recipe_type, cx))
        })
        .collect()
}

pub(super) fn category_options(recipe_type: RecipeType, cx: &App) -> Vec<OptionLabel<String>> {
    let mut options = vec![OptionLabel::new(
        String::new(),
        tr(cx, "recipe-generator.category.none"),
    )];
    if let Some(values) = get_recipe_category_options(recipe_type) {
        for value in values {
            options.push(OptionLabel::new(
                (*value).to_string(),
                RecipeGenerator::category_label(value, cx),
            ));
        }
    }
    options
}

pub(super) fn trim_options(cx: &App) -> Vec<OptionLabel<String>> {
    let mut options = vec![OptionLabel::new(
        String::new(),
        tr(cx, "recipe-generator.trim.none"),
    )];
    for pattern in TRIM_PATTERNS {
        options.push(OptionLabel::new(
            format!("minecraft:{pattern}"),
            pattern.to_string(),
        ));
    }
    options
}

/// The result slot whose stack count is editable, if any.
pub(super) fn result_count_slot(recipe_type: RecipeType) -> Option<RecipeSlot> {
    match recipe_type {
        RecipeType::Crafting => Some(RecipeSlot::CraftingResult),
        RecipeType::Brewing => Some(RecipeSlot::BrewingResult),
        RecipeType::Stonecutter => Some(RecipeSlot::StonecutterResult),
        _ => None,
    }
}

/// The largest stack count a result slot accepts.
pub(super) fn result_count_max(recipe_type: RecipeType) -> u32 {
    if recipe_type == RecipeType::Brewing {
        99
    } else {
        64
    }
}

pub(super) fn load_version_data(
    resources: &axlauncher_lab_minecraft::Resources,
    version: JavaVersionId,
    locale: &str,
) -> Result<LoadedResources, String> {
    let loaded = resources
        .load_version_resources(version)
        .map_err(|error| error.to_string())?;
    let textures = build_textures(resources, &loaded);
    let palette = palette_entries(resources, &loaded, locale);
    let potions: Vec<String> = resources
        .potion_ids()
        .map(|ids| ids.to_vec())
        .unwrap_or_default();
    let potion_names = potion_names(resources, &potions, locale);
    let potion_items = resources
        .potion_items()
        .map(|items| items.to_vec())
        .unwrap_or_default();
    Ok((
        loaded,
        textures,
        palette,
        potions,
        potion_names,
        potion_items,
    ))
}

fn palette_entries(
    resources: &axlauncher_lab_minecraft::Resources,
    loaded: &LoadedVersionResources,
    locale: &str,
) -> Vec<PaletteItem> {
    let mut entries = Vec::with_capacity(loaded.items.len());
    for item in loaded.items.iter() {
        let name = resources
            .resolve_recipe_item_name(&item.id, locale, &item.name)
            .unwrap_or_else(|_| item.name.clone());
        entries.push(PaletteItem {
            id: item.id.clone(),
            name,
            texture: item.texture.clone(),
        });
    }
    entries
}

fn potion_names(
    resources: &axlauncher_lab_minecraft::Resources,
    potions: &[String],
    locale: &str,
) -> HashMap<String, String> {
    let mut names = HashMap::with_capacity(potions.len());
    for id in potions {
        let name = resources
            .resolve_recipe_potion_name(id, locale)
            .unwrap_or_else(|_| id.clone());
        names.insert(id.clone(), name);
    }
    names
}

/// Crops every item texture of the loaded version for the icon cache.
fn build_textures(
    resources: &axlauncher_lab_minecraft::Resources,
    loaded: &LoadedVersionResources,
) -> HashMap<String, image::RgbaImage> {
    let Ok(layout) = resources.atlas_layout() else {
        return HashMap::new();
    };
    let Ok(atlas) = resources.atlas_image() else {
        return HashMap::new();
    };
    loaded
        .items
        .iter()
        .filter_map(|item: &ItemInfo| {
            let texture = item.texture.as_deref()?;
            let rect = layout.get(texture)?;
            Some((
                texture.to_string(),
                axlauncher_lab_minecraft::crop(&atlas, *rect)?,
            ))
        })
        .collect()
}
