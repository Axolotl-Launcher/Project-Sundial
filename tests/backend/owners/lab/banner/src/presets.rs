// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::patterns::BannerPattern;
use crate::patterns::MAX_BANNER_LAYERS;

#[test]
fn presets_cover_every_section_and_build_valid_designs() {
    assert_eq!(BANNER_PRESETS.len(), 74);
    assert_eq!(presets_in_section(BannerPresetSection::Patterns).count(), 8);
    assert_eq!(
        presets_in_section(BannerPresetSection::Uppercase).count(),
        26
    );
    assert_eq!(
        presets_in_section(BannerPresetSection::Lowercase).count(),
        26
    );
    assert_eq!(presets_in_section(BannerPresetSection::Digits).count(), 10);
    assert_eq!(presets_in_section(BannerPresetSection::Suits).count(), 4);
    let end_city = BANNER_PRESETS.iter().find(|p| p.id == "end-city").unwrap();
    let design = end_city.design();
    assert_eq!(design.base_color, DyeColor::Magenta);
    assert_eq!(design.layers.len(), 2);
    assert_eq!(design.layers[0].pattern, BannerPattern::TriangleBottom);
    let upper_a = BANNER_PRESETS
        .iter()
        .find(|p| p.id == "letter-upper-a")
        .unwrap();
    assert_eq!(upper_a.label, Some("A"));
    assert_eq!(upper_a.design().layers.len(), 5);
    assert!(
        BANNER_PRESETS
            .iter()
            .all(|preset| preset.design().layer_count() <= MAX_BANNER_LAYERS)
    );
}
