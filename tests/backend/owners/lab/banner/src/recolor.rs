// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;

#[test]
fn color_usage_counts_layers_and_replacement_reports_changes() {
    let design = BannerDesign {
        base_color: DyeColor::Red,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::White,
            },
            BannerLayer {
                pattern: BannerPattern::Circle,
                color: DyeColor::White,
            },
            BannerLayer {
                pattern: BannerPattern::Flower,
                color: DyeColor::Black,
            },
        ],
    };
    let usage = describe_color_usage(&design);
    assert_eq!(usage.len(), 3);
    assert_eq!(
        usage[0],
        BannerColorUsage {
            color: DyeColor::White,
            layers: 2,
            base: false
        }
    );
    assert!(
        usage
            .iter()
            .any(|u| u.color == DyeColor::Red && u.base && u.layers == 0)
    );

    let options = BannerColorReplaceOptions {
        colors: vec![DyeColor::White],
        target: DyeColor::Yellow,
        include_base: None,
    };
    let replaced = replace_banner_colors(&design, &options).unwrap();
    assert_eq!(replaced.layers[0].color, DyeColor::Yellow);
    assert_eq!(replaced.layers[1].color, DyeColor::Yellow);
    assert_eq!(replaced.layers[2].color, DyeColor::Black);
    assert_eq!(replaced.base_color, DyeColor::Red);

    let no_base = BannerColorReplaceOptions {
        colors: vec![DyeColor::Red],
        target: DyeColor::Blue,
        include_base: Some(false),
    };
    assert_eq!(replace_banner_colors(&design, &no_base), None);
    let with_base = BannerColorReplaceOptions {
        include_base: Some(true),
        ..no_base
    };
    assert_eq!(
        replace_banner_colors(&design, &with_base)
            .unwrap()
            .base_color,
        DyeColor::Blue
    );
}
