// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preset designs documented on the Minecraft Wiki: structure banners,
//! single-pattern showcases and the letter, number and card suit alphabets.

use crate::colors::DyeColor;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;

/// Presets are grouped in the picker; the order here is the order of the sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BannerPresetSection {
    Patterns,
    Uppercase,
    Lowercase,
    Digits,
    Suits,
}

pub const PRESET_SECTIONS: [BannerPresetSection; 5] = [
    BannerPresetSection::Patterns,
    BannerPresetSection::Uppercase,
    BannerPresetSection::Lowercase,
    BannerPresetSection::Digits,
    BannerPresetSection::Suits,
];

pub struct BannerPreset {
    pub id: &'static str,
    pub section: BannerPresetSection,
    /// Literal caption for glyph presets such as `A` or `7`, which need no translation.
    pub label: Option<&'static str>,
    /// Base color the preset starts from; also drives the preset card preview.
    pub base: DyeColor,
    pub layers: &'static [(BannerPattern, DyeColor)],
}

impl BannerPreset {
    pub fn design(&self) -> BannerDesign {
        BannerDesign {
            base_color: self.base,
            layers: self
                .layers
                .iter()
                .map(|&(pattern, color)| BannerLayer { pattern, color })
                .collect(),
        }
    }
}

pub use crate::presets_data::BANNER_PRESETS;

/// Presets of one picker section, in declaration order.
pub fn presets_in_section(
    section: BannerPresetSection,
) -> impl Iterator<Item = &'static BannerPreset> {
    BANNER_PRESETS
        .iter()
        .filter(move |preset| preset.section == section)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/presets.rs"]
mod tests;
