// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition banner patterns grouped as the Minecraft Wiki documents them.

use serde::{Deserialize, Serialize};

/// Survival limit for the number of patterns a single banner can hold.
pub const MAX_BANNER_LAYERS: usize = 6;

/// Categories the pattern picker groups patterns under, in display order.
pub const BANNER_PATTERN_CATEGORIES: [BannerPatternCategory; 8] = [
    BannerPatternCategory::Base,
    BannerPatternCategory::Stripes,
    BannerPatternCategory::Halves,
    BannerPatternCategory::Shapes,
    BannerPatternCategory::Borders,
    BannerPatternCategory::Background,
    BannerPatternCategory::Gradients,
    BannerPatternCategory::Icons,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerPatternCategory {
    Base,
    Stripes,
    Halves,
    Shapes,
    Borders,
    Background,
    Gradients,
    Icons,
}

/// A `minecraft:banner_pattern` registry entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerPattern {
    Base,
    StripeBottom,
    StripeTop,
    StripeLeft,
    StripeRight,
    StripeCenter,
    StripeMiddle,
    StripeDownright,
    StripeDownleft,
    SmallStripes,
    Cross,
    StraightCross,
    DiagonalLeft,
    DiagonalRight,
    DiagonalUpLeft,
    DiagonalUpRight,
    HalfVertical,
    HalfVerticalRight,
    HalfHorizontal,
    HalfHorizontalBottom,
    SquareBottomLeft,
    SquareBottomRight,
    SquareTopLeft,
    SquareTopRight,
    TriangleBottom,
    TriangleTop,
    TrianglesBottom,
    TrianglesTop,
    Circle,
    Rhombus,
    Border,
    CurlyBorder,
    Bricks,
    Gradient,
    GradientUp,
    Creeper,
    Skull,
    Flower,
    Mojang,
    Globe,
    Piglin,
    Flow,
    Guster,
}

pub struct BannerPatternDefinition {
    pub pattern: BannerPattern,
    pub id: &'static str,
    pub category: BannerPatternCategory,
    /// Banner pattern item the loom consumes (never used up) for this pattern.
    pub pattern_item: Option<&'static str>,
    /// Short code the 1.8 – 1.12.2 `Patterns` list stores instead of the name.
    pub short_code: Option<&'static str>,
    /// First game version that ships this pattern; `None` for the 1.13 base set.
    pub since: Option<&'static str>,
}

macro_rules! pattern {
    ($pattern:ident, $id:literal, $category:ident, $item:expr, $short:expr, $since:expr) => {
        BannerPatternDefinition {
            pattern: BannerPattern::$pattern,
            id: $id,
            category: BannerPatternCategory::$category,
            pattern_item: $item,
            short_code: $short,
            since: $since,
        }
    };
}

const ITEM_BORDURE: &str = "minecraft:bordure_indented_banner_pattern";
const ITEM_MASONED: &str = "minecraft:field_masoned_banner_pattern";
const ITEM_CREEPER: &str = "minecraft:creeper_banner_pattern";
const ITEM_SKULL: &str = "minecraft:skull_banner_pattern";
const ITEM_FLOWER: &str = "minecraft:flower_banner_pattern";
const ITEM_MOJANG: &str = "minecraft:mojang_banner_pattern";
const ITEM_GLOBE: &str = "minecraft:globe_banner_pattern";
const ITEM_PIGLIN: &str = "minecraft:piglin_banner_pattern";
const ITEM_FLOW: &str = "minecraft:flow_banner_pattern";
const ITEM_GUSTER: &str = "minecraft:guster_banner_pattern";

#[rustfmt::skip]
const DEFINITIONS: [BannerPatternDefinition; 43] = [
    pattern!(Base, "base", Base, None, Some("b"), None),
    pattern!(StripeBottom, "stripe_bottom", Stripes, None, Some("bs"), None),
    pattern!(StripeTop, "stripe_top", Stripes, None, Some("ts"), None),
    pattern!(StripeLeft, "stripe_left", Stripes, None, Some("ls"), None),
    pattern!(StripeRight, "stripe_right", Stripes, None, Some("rs"), None),
    pattern!(StripeCenter, "stripe_center", Stripes, None, Some("cs"), None),
    pattern!(StripeMiddle, "stripe_middle", Stripes, None, Some("ms"), None),
    pattern!(StripeDownright, "stripe_downright", Stripes, None, Some("drs"), None),
    pattern!(StripeDownleft, "stripe_downleft", Stripes, None, Some("dls"), None),
    pattern!(SmallStripes, "small_stripes", Stripes, None, Some("ss"), None),
    pattern!(Cross, "cross", Stripes, None, Some("cr"), None),
    pattern!(StraightCross, "straight_cross", Stripes, None, Some("sc"), None),
    pattern!(DiagonalLeft, "diagonal_left", Halves, None, Some("ld"), None),
    pattern!(DiagonalRight, "diagonal_right", Halves, None, Some("rud"), None),
    pattern!(DiagonalUpLeft, "diagonal_up_left", Halves, None, Some("lud"), None),
    pattern!(DiagonalUpRight, "diagonal_up_right", Halves, None, Some("rd"), None),
    pattern!(HalfVertical, "half_vertical", Halves, None, Some("vh"), None),
    pattern!(HalfVerticalRight, "half_vertical_right", Halves, None, Some("vhr"), None),
    pattern!(HalfHorizontal, "half_horizontal", Halves, None, Some("hh"), None),
    pattern!(HalfHorizontalBottom, "half_horizontal_bottom", Halves, None, Some("hhb"), None),
    pattern!(SquareBottomLeft, "square_bottom_left", Shapes, None, Some("bl"), None),
    pattern!(SquareBottomRight, "square_bottom_right", Shapes, None, Some("br"), None),
    pattern!(SquareTopLeft, "square_top_left", Shapes, None, Some("tl"), None),
    pattern!(SquareTopRight, "square_top_right", Shapes, None, Some("tr"), None),
    pattern!(TriangleBottom, "triangle_bottom", Shapes, None, Some("bt"), None),
    pattern!(TriangleTop, "triangle_top", Shapes, None, Some("tt"), None),
    pattern!(TrianglesBottom, "triangles_bottom", Shapes, None, Some("bts"), None),
    pattern!(TrianglesTop, "triangles_top", Shapes, None, Some("tts"), None),
    pattern!(Circle, "circle", Shapes, None, Some("mc"), None),
    pattern!(Rhombus, "rhombus", Shapes, None, Some("mr"), None),
    pattern!(Border, "border", Borders, None, Some("bo"), None),
    pattern!(CurlyBorder, "curly_border", Borders, Some(ITEM_BORDURE), Some("cbo"), None),
    pattern!(Bricks, "bricks", Background, Some(ITEM_MASONED), Some("bri"), None),
    pattern!(Gradient, "gradient", Gradients, None, Some("gra"), None),
    pattern!(GradientUp, "gradient_up", Gradients, None, Some("gru"), None),
    pattern!(Creeper, "creeper", Icons, Some(ITEM_CREEPER), Some("cre"), None),
    pattern!(Skull, "skull", Icons, Some(ITEM_SKULL), Some("sku"), None),
    pattern!(Flower, "flower", Icons, Some(ITEM_FLOWER), Some("flo"), None),
    pattern!(Mojang, "mojang", Icons, Some(ITEM_MOJANG), Some("moj"), None),
    pattern!(Globe, "globe", Icons, Some(ITEM_GLOBE), Some("glb"), Some("1.14")),
    pattern!(Piglin, "piglin", Icons, Some(ITEM_PIGLIN), Some("pig"), Some("1.16")),
    pattern!(Flow, "flow", Icons, Some(ITEM_FLOW), None, Some("1.20.5")),
    pattern!(Guster, "guster", Icons, Some(ITEM_GUSTER), None, Some("1.20.5")),
];

// no-trace: pure banner domain computation; no I/O or span context.
pub fn pattern_definition(pattern: BannerPattern) -> &'static BannerPatternDefinition {
    &DEFINITIONS[pattern as usize]
}

/// Accepts `stripe_bottom`, `minecraft:stripe_bottom`, a 1.12 short code and mixed case.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn normalize_banner_pattern(value: &str) -> Option<BannerPattern> {
    let normalized = value.trim().to_ascii_lowercase();
    let normalized = normalized.strip_prefix("minecraft:").unwrap_or(&normalized);
    DEFINITIONS
        .iter()
        .find(|definition| definition.id == normalized || definition.short_code == Some(normalized))
        .map(|definition| definition.pattern)
}

// no-trace: pure banner domain computation; no I/O or span context.
pub fn patterns_in_category(category: BannerPatternCategory) -> Vec<BannerPattern> {
    DEFINITIONS
        .iter()
        .filter(|definition| definition.category == category)
        .map(|definition| definition.pattern)
        .collect()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/patterns.rs"]
mod tests;
