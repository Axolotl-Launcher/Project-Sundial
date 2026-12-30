// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preset designs documented on the Minecraft Wiki: structure banners,
//! single-pattern showcases and the letter, number and card suit alphabets.

pub use crate::presets_data::{BANNER_PRESETS, BannerPreset, BannerPresetSection, PRESET_SECTIONS};

/// Presets of one picker section, in declaration order.
// no-trace: pure banner domain computation; no I/O or span context.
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
