// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Crafting and loom materials a banner design needs.

use crate::colors::{DyeColor, DyeColor as Color};
use crate::design::BannerDesign;
use crate::patterns::pattern_definition;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerDyeTotal {
    pub color: DyeColor,
    pub count: usize,
    pub item: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerMaterials {
    /// Banner item the design starts from, always one. Its color is the base color.
    pub banner_item: String,
    /// Dyes the loom consumes, one per pattern layer. The base color is not
    /// counted: a banner gets its base color from the wool it is crafted with.
    pub dyes: Vec<BannerDyeTotal>,
    /// Banner pattern items the loom requires, never consumed, one entry per kind.
    pub pattern_items: Vec<String>,
    pub layer_count: usize,
}

// no-trace: pure banner domain computation; no I/O or span context.
pub fn describe_banner_materials(design: &BannerDesign) -> BannerMaterials {
    let mut totals = [0_usize; 16];
    for layer in &design.layers {
        totals[layer.color as usize] += 1;
    }
    let dyes = Color::ALL
        .into_iter()
        .filter(|&color| totals[color as usize] > 0)
        .map(|color| BannerDyeTotal {
            color,
            count: totals[color as usize],
            item: color.dye_item(),
        })
        .collect();
    let mut pattern_items: Vec<String> = Vec::new();
    for layer in &design.layers {
        if let Some(item) = pattern_definition(layer.pattern).pattern_item
            && !pattern_items.iter().any(|existing| existing == item)
        {
            pattern_items.push(item.to_owned());
        }
    }
    BannerMaterials {
        banner_item: design.base_color.banner_item(),
        dyes,
        pattern_items,
        layer_count: design.layers.len(),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/materials.rs"]
mod tests;
