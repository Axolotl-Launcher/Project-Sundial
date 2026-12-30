// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recoloring: which dyes a design paints and swapping one set for another.

use crate::colors::DyeColor;
use crate::design::BannerDesign;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BannerColorUsage {
    pub color: DyeColor,
    /// Pattern layers painted in this color.
    pub layers: usize,
    /// Whether the base of the banner is filled in this color.
    pub base: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerColorReplaceOptions {
    /// Colors that change; every other color keeps its own.
    pub colors: Vec<DyeColor>,
    /// Color every match becomes.
    pub target: DyeColor,
    /// Whether the base is recolored when its color is being replaced. Defaults to true.
    pub include_base: Option<bool>,
}

/// The colors a design paints, in dye order, with how often each one appears.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn describe_color_usage(design: &BannerDesign) -> Vec<BannerColorUsage> {
    DyeColor::ALL
        .into_iter()
        .map(|color| BannerColorUsage {
            color,
            layers: design
                .layers
                .iter()
                .filter(|layer| layer.color == color)
                .count(),
            base: design.base_color == color,
        })
        .filter(|usage| usage.layers > 0 || usage.base)
        .collect()
}

/// Rewrites every layer painted in one of `colors` to `target`. The base
/// follows the same rule unless `include_base` is off. Returns `None` when
/// nothing changes, so callers can skip a history entry for a no-op.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn replace_banner_colors(
    design: &BannerDesign,
    options: &BannerColorReplaceOptions,
) -> Option<BannerDesign> {
    let include_base = options.include_base.unwrap_or(true);
    let mut changed = false;
    let layers = design
        .layers
        .iter()
        .map(|layer| {
            if options.colors.contains(&layer.color) && layer.color != options.target {
                changed = true;
                crate::design::BannerLayer {
                    color: options.target,
                    ..*layer
                }
            } else {
                *layer
            }
        })
        .collect();
    let base_color = if include_base
        && options.colors.contains(&design.base_color)
        && design.base_color != options.target
    {
        changed = true;
        options.target
    } else {
        design.base_color
    };
    changed.then_some(BannerDesign { base_color, layers })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/recolor.rs"]
mod tests;
