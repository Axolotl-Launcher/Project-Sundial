// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition banner designs: dye colors, pattern definitions and masks,
//! front-face rendering, preset galleries, recoloring, materials and item data.

mod colors;
mod design;
mod history;
mod masks;
mod materials;
mod patterns;
mod presets;
mod presets_data;
mod recolor;
mod render;

pub use colors::DyeColor;
pub use design::{BannerDesign, BannerLayer};
pub use history::{DesignHistory, MAX_HISTORY};
pub use masks::{BANNER_FACE_HEIGHT, BANNER_FACE_WIDTH};
pub use materials::{BannerDyeTotal, BannerMaterials, describe_banner_materials};
pub use patterns::{
    BANNER_PATTERN_CATEGORIES, BannerPattern, BannerPatternCategory, MAX_BANNER_LAYERS,
    normalize_banner_pattern, pattern_definition, patterns_in_category,
};
pub use presets::{
    BANNER_PRESETS, BannerPreset, BannerPresetSection, PRESET_SECTIONS, presets_in_section,
};
pub use recolor::{
    BannerColorReplaceOptions, BannerColorUsage, describe_color_usage, replace_banner_colors,
};
pub use render::{render_banner_pixels, render_layer_pixels};

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/lib.rs"]
mod tests;
