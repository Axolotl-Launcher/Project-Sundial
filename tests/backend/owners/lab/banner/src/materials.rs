// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;

#[test]
fn materials_list_the_banner_dyes_and_unique_pattern_items() {
    let design = BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::Creeper,
                color: DyeColor::Black,
            },
            BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Black,
            },
            BannerLayer {
                pattern: BannerPattern::Skull,
                color: DyeColor::White,
            },
        ],
    };
    let materials = describe_banner_materials(&design);
    assert_eq!(materials.banner_item, "minecraft:blue_banner");
    assert_eq!(materials.layer_count, 3);
    assert_eq!(
        materials.dyes,
        vec![
            BannerDyeTotal {
                color: DyeColor::White,
                count: 1,
                item: "minecraft:white_dye".into()
            },
            BannerDyeTotal {
                color: DyeColor::Black,
                count: 2,
                item: "minecraft:black_dye".into()
            },
        ]
    );
    assert_eq!(
        materials.pattern_items,
        vec![
            "minecraft:creeper_banner_pattern".to_string(),
            "minecraft:skull_banner_pattern".to_string(),
        ]
    );
    let plain = describe_banner_materials(&BannerDesign::new(DyeColor::White));
    assert!(plain.dyes.is_empty());
    assert!(plain.pattern_items.is_empty());
}
