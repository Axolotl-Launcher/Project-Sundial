// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recipe generator domain: Java recipe JSON, naming, validation, datapack
//! encoding and preview rendering. Pure data work with no UI, filesystem or
//! network access.

#![forbid(unsafe_code)]

mod context;
mod datapack;
mod engine;
mod formatter;
mod identifier;
mod layouts;
mod model;
mod naming;
mod preview;
mod project;
mod validation;
mod versions;

pub use context::{ResolvedSlot, SlotContext};
pub use datapack::{
    DatapackError, DatapackRecipe, DatapackTag, DatapackTimestamp, PACK_DESCRIPTION, PackContent,
    PackFile, create_datapack_description, create_datapack_file_name, create_datapack_files,
    create_datapack_zip, create_pack_mcmeta, create_tag_files, current_datapack_file_name,
};
pub use engine::{
    RecipeError, generate_java_recipe, get_crafting_grid_values, parse_recipe_json_object,
};
pub use formatter::JavaRecipeFormatter;
pub use identifier::ItemRef;
pub use layouts::{
    RECIPE_IMAGE_HEIGHT, RECIPE_IMAGE_WIDTH, RecipeLayout, SlotBox, get_recipe_layout, hit_slot,
    layout_target_slot,
};
pub use model::{
    BrewingState, CookingOptions, CraftingOptions, CustomItem, CustomTag, NameMode,
    PROJECT_VERSION, RecipeProject, RecipeSlot, RecipeState, RecipeType, SlotValue,
    SmithingOptions, TagEntryKind, TagValue,
};
pub use naming::{
    ResolvedRecipeNaming, get_auto_name_candidates, get_auto_recipe_name, get_current_recipe_name,
    resolve_recipe_names, sanitize_recipe_name,
};
pub use preview::{
    PREVIEW_EXPORT_SCALE, PreviewError, PreviewSlot, encode_preview_png, render_preview,
};
pub use project::{
    migrate_recipe_project, parse_recipe_project, serialize_recipe_project, switch_project_version,
};
pub use validation::{RecipeIssue, RecipeIssueCode, validate_recipe};
pub use versions::{
    ALL_RECIPE_TYPES, CookingAppliance, DEFAULT_COOKING_TIME, TRIM_PATTERNS,
    coerce_recipe_type_for_version, convert_cooking_time, default_cooking_time,
    get_recipe_category_options, get_supported_recipe_types, is_recipe_type_available,
    result_slots_for_type, slot_keys_for_type, supports_custom_tags, supports_item_tags,
    supports_recipe_category, supports_show_notification, supports_smithing_trim_pattern,
    supports_vanilla_tag_list,
};
