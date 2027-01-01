// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub use crate::presets_data::{BANNER_PRESETS, BannerPreset, BannerPresetSection, PRESET_SECTIONS};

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
