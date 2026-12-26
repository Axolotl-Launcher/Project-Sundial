// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Message keys for banner patterns, dye colors, preset sections and items.

use axlauncher_core::desktop::banner_designer::{
    BannerPattern, BannerPatternCategory, BannerPresetSection, DyeColor,
};

pub(super) fn color_key(color: DyeColor) -> &'static str {
    match color {
        DyeColor::White => "banner-designer.color.white",
        DyeColor::Orange => "banner-designer.color.orange",
        DyeColor::Magenta => "banner-designer.color.magenta",
        DyeColor::LightBlue => "banner-designer.color.light-blue",
        DyeColor::Yellow => "banner-designer.color.yellow",
        DyeColor::Lime => "banner-designer.color.lime",
        DyeColor::Pink => "banner-designer.color.pink",
        DyeColor::Gray => "banner-designer.color.gray",
        DyeColor::LightGray => "banner-designer.color.light-gray",
        DyeColor::Cyan => "banner-designer.color.cyan",
        DyeColor::Purple => "banner-designer.color.purple",
        DyeColor::Blue => "banner-designer.color.blue",
        DyeColor::Brown => "banner-designer.color.brown",
        DyeColor::Green => "banner-designer.color.green",
        DyeColor::Red => "banner-designer.color.red",
        DyeColor::Black => "banner-designer.color.black",
    }
}

pub(super) fn pattern_key(pattern: BannerPattern) -> &'static str {
    match pattern {
        BannerPattern::Base => "banner-designer.pattern.base",
        BannerPattern::StripeBottom => "banner-designer.pattern.stripe-bottom",
        BannerPattern::StripeTop => "banner-designer.pattern.stripe-top",
        BannerPattern::StripeLeft => "banner-designer.pattern.stripe-left",
        BannerPattern::StripeRight => "banner-designer.pattern.stripe-right",
        BannerPattern::StripeCenter => "banner-designer.pattern.stripe-center",
        BannerPattern::StripeMiddle => "banner-designer.pattern.stripe-middle",
        BannerPattern::StripeDownright => "banner-designer.pattern.stripe-downright",
        BannerPattern::StripeDownleft => "banner-designer.pattern.stripe-downleft",
        BannerPattern::SmallStripes => "banner-designer.pattern.small-stripes",
        BannerPattern::Cross => "banner-designer.pattern.cross",
        BannerPattern::StraightCross => "banner-designer.pattern.straight-cross",
        BannerPattern::DiagonalLeft => "banner-designer.pattern.diagonal-left",
        BannerPattern::DiagonalRight => "banner-designer.pattern.diagonal-right",
        BannerPattern::DiagonalUpLeft => "banner-designer.pattern.diagonal-up-left",
        BannerPattern::DiagonalUpRight => "banner-designer.pattern.diagonal-up-right",
        BannerPattern::HalfVertical => "banner-designer.pattern.half-vertical",
        BannerPattern::HalfVerticalRight => "banner-designer.pattern.half-vertical-right",
        BannerPattern::HalfHorizontal => "banner-designer.pattern.half-horizontal",
        BannerPattern::HalfHorizontalBottom => "banner-designer.pattern.half-horizontal-bottom",
        BannerPattern::SquareBottomLeft => "banner-designer.pattern.square-bottom-left",
        BannerPattern::SquareBottomRight => "banner-designer.pattern.square-bottom-right",
        BannerPattern::SquareTopLeft => "banner-designer.pattern.square-top-left",
        BannerPattern::SquareTopRight => "banner-designer.pattern.square-top-right",
        BannerPattern::TriangleBottom => "banner-designer.pattern.triangle-bottom",
        BannerPattern::TriangleTop => "banner-designer.pattern.triangle-top",
        BannerPattern::TrianglesBottom => "banner-designer.pattern.triangles-bottom",
        BannerPattern::TrianglesTop => "banner-designer.pattern.triangles-top",
        BannerPattern::Circle => "banner-designer.pattern.circle",
        BannerPattern::Rhombus => "banner-designer.pattern.rhombus",
        BannerPattern::Border => "banner-designer.pattern.border",
        BannerPattern::CurlyBorder => "banner-designer.pattern.curly-border",
        BannerPattern::Bricks => "banner-designer.pattern.bricks",
        BannerPattern::Gradient => "banner-designer.pattern.gradient",
        BannerPattern::GradientUp => "banner-designer.pattern.gradient-up",
        BannerPattern::Creeper => "banner-designer.pattern.creeper",
        BannerPattern::Skull => "banner-designer.pattern.skull",
        BannerPattern::Flower => "banner-designer.pattern.flower",
        BannerPattern::Mojang => "banner-designer.pattern.mojang",
        BannerPattern::Globe => "banner-designer.pattern.globe",
        BannerPattern::Piglin => "banner-designer.pattern.piglin",
        BannerPattern::Flow => "banner-designer.pattern.flow",
        BannerPattern::Guster => "banner-designer.pattern.guster",
    }
}

pub(super) fn category_key(category: BannerPatternCategory) -> &'static str {
    match category {
        BannerPatternCategory::Base => "banner-designer.pattern-category.base",
        BannerPatternCategory::Stripes => "banner-designer.pattern-category.stripes",
        BannerPatternCategory::Halves => "banner-designer.pattern-category.halves",
        BannerPatternCategory::Shapes => "banner-designer.pattern-category.shapes",
        BannerPatternCategory::Borders => "banner-designer.pattern-category.borders",
        BannerPatternCategory::Background => "banner-designer.pattern-category.background",
        BannerPatternCategory::Gradients => "banner-designer.pattern-category.gradients",
        BannerPatternCategory::Icons => "banner-designer.pattern-category.icons",
    }
}

pub(super) fn preset_section_key(section: BannerPresetSection) -> &'static str {
    match section {
        BannerPresetSection::Patterns => "banner-designer.preset-section.patterns",
        BannerPresetSection::Uppercase => "banner-designer.preset-section.uppercase",
        BannerPresetSection::Lowercase => "banner-designer.preset-section.lowercase",
        BannerPresetSection::Digits => "banner-designer.preset-section.digits",
        BannerPresetSection::Suits => "banner-designer.preset-section.suits",
    }
}

pub(super) fn preset_name_key(id: &str) -> Option<&'static str> {
    match id {
        "end-city" => Some("banner-designer.preset.end-city"),
        "mansion-bedroom" => Some("banner-designer.preset.mansion-bedroom"),
        "creeper" => Some("banner-designer.preset.creeper"),
        "skull" => Some("banner-designer.preset.skull"),
        "mojang" => Some("banner-designer.preset.mojang"),
        "globe" => Some("banner-designer.preset.globe"),
        "snout" => Some("banner-designer.preset.snout"),
        "gradient" => Some("banner-designer.preset.gradient"),
        "suit-heart" => Some("banner-designer.preset.suit-heart"),
        "suit-diamond" => Some("banner-designer.preset.suit-diamond"),
        "suit-spade" => Some("banner-designer.preset.suit-spade"),
        "suit-club" => Some("banner-designer.preset.suit-club"),
        _ => None,
    }
}

/// Display name key for a banner pattern item id.
pub(super) fn pattern_item_key(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:bordure_indented_banner_pattern" => {
            Some("banner-designer.item.bordure-indented")
        }
        "minecraft:field_masoned_banner_pattern" => Some("banner-designer.item.field-masoned"),
        "minecraft:creeper_banner_pattern" => Some("banner-designer.item.creeper"),
        "minecraft:skull_banner_pattern" => Some("banner-designer.item.skull"),
        "minecraft:flower_banner_pattern" => Some("banner-designer.item.flower"),
        "minecraft:mojang_banner_pattern" => Some("banner-designer.item.mojang"),
        "minecraft:globe_banner_pattern" => Some("banner-designer.item.globe"),
        "minecraft:piglin_banner_pattern" => Some("banner-designer.item.piglin"),
        "minecraft:flow_banner_pattern" => Some("banner-designer.item.flow"),
        "minecraft:guster_banner_pattern" => Some("banner-designer.item.guster"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/lab/src/banner_designer/names.rs"]
mod tests;
