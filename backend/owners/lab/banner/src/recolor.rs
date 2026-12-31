// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::colors::DyeColor;
use crate::design::BannerDesign;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BannerColorUsage {
    pub color: DyeColor,
    pub layers: usize,
    pub base: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerColorReplaceOptions {
    pub colors: Vec<DyeColor>,
    pub target: DyeColor,
    pub include_base: Option<bool>,
}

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
