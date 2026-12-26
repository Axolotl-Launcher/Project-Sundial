// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition banner designs: dye colors, pattern definitions and masks,
//! front-face rendering, preset galleries, recoloring, materials and item data.

mod colors;
mod design;
mod history;
mod patterns;

pub use colors::DyeColor;
pub use design::{BannerDesign, BannerLayer};
pub use history::{DesignHistory, MAX_HISTORY};
pub use patterns::{
    BANNER_PATTERN_CATEGORIES, BannerPattern, BannerPatternCategory, MAX_BANNER_LAYERS,
    normalize_banner_pattern, pattern_definition, patterns_in_category,
};

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/lib.rs"]
mod tests;
