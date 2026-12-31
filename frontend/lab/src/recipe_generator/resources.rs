// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) type LoadedResources = (
    Arc<LoadedVersionResources>,
    HashMap<String, image::RgbaImage>,
    Vec<ItemInfo>,
    Vec<String>,
    HashMap<String, String>,
    Vec<PotionItem>,
);

fn type_key(recipe_type: RecipeType) -> &'static str {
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

fn category_key(category: &str) -> &'static str {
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

pub(super) fn type_label(recipe_type: RecipeType, cx: &App) -> String {
    tr(cx, type_key(recipe_type)).to_string()
}

pub(super) fn version_options(cx: &App) -> Vec<OptionLabel<JavaVersionId>> {
    axlauncher_lab_minecraft::JAVA_VERSIONS
        .iter()
        .map(|meta| {
            OptionLabel::new(
                meta.id,
                tr(cx, "recipe-generator.version-label").replace("{version}", meta.id.as_str()),
            )
        })
        .collect()
}

pub(super) fn name_mode_options(cx: &App) -> Vec<OptionLabel<NameMode>> {
    vec![
        OptionLabel::new(NameMode::Auto, tr(cx, "recipe-generator.name-mode.auto")),
        OptionLabel::new(
            NameMode::Manual,
            tr(cx, "recipe-generator.name-mode.manual"),
        ),
    ]
}

pub(super) fn type_options(version: JavaVersionId, cx: &App) -> Vec<OptionLabel<RecipeType>> {
    get_supported_recipe_types(version)
        .into_iter()
        .map(|recipe_type| OptionLabel::new(recipe_type, type_label(recipe_type, cx)))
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
                tr(cx, category_key(value)),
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

pub(super) fn result_count_slot(recipe_type: RecipeType) -> Option<RecipeSlot> {
    match recipe_type {
        RecipeType::Crafting => Some(RecipeSlot::CraftingResult),
        RecipeType::Brewing => Some(RecipeSlot::BrewingResult),
        RecipeType::Stonecutter => Some(RecipeSlot::StonecutterResult),
        _ => None,
    }
}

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
    let palette = palette_entries(resources, &loaded, locale);
    let potions: Vec<String> = resources
        .potion_ids()
        .map_err(|error| error.to_string())?
        .iter()
        .filter(|id| axlauncher_recipe::is_potion_available(version, id))
        .cloned()
        .collect();
    let potion_names = potion_names(resources, &potions, locale);
    let potion_items: Vec<PotionItem> = resources
        .potion_items()
        .map_err(|error| error.to_string())?
        .iter()
        .filter(|row| axlauncher_recipe::is_potion_available(version, &row.potion))
        .cloned()
        .collect();
    let textures = build_textures(resources, &loaded, &potion_items)?;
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
) -> Vec<ItemInfo> {
    let items = loaded.iter_items();
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let name = resources
            .resolve_recipe_item_name(&item.id, locale, &item.name)
            .unwrap_or_else(|_| item.name.clone());
        entries.push(ItemInfo {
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
        let base = id
            .strip_prefix("minecraft:long_")
            .or_else(|| id.strip_prefix("minecraft:strong_"))
            .unwrap_or(id);
        let name = resources
            .resolve_recipe_potion_name(base, locale)
            .unwrap_or_else(|_| id.clone());
        names.insert(id.clone(), name);
    }
    names
}

fn build_textures(
    resources: &axlauncher_lab_minecraft::Resources,
    loaded: &LoadedVersionResources,
    potion_items: &[PotionItem],
) -> Result<HashMap<String, image::RgbaImage>, String> {
    let layout = resources
        .atlas_layout()
        .map_err(|error| error.to_string())?;
    let atlas = resources.atlas_image().map_err(|error| error.to_string())?;
    let items = loaded.iter_items().filter_map(|item| item.texture.as_ref());
    let potions = potion_items.iter().filter_map(|item| item.texture.as_ref());
    let mut textures = HashMap::new();
    for texture in items.chain(potions) {
        if textures.contains_key(texture) {
            continue;
        }
        if let Some(rect) = layout.get(texture)
            && let Some(image) = axlauncher_lab_minecraft::crop(&atlas, *rect)
        {
            textures.insert(texture.clone(), image);
        }
    }
    Ok(textures)
}
