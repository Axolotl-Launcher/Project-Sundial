// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn designs_keep_their_layers_when_previewing_a_replacement() {
    let design = BannerDesign {
        base_color: DyeColor::White,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::StripeBottom,
                color: DyeColor::Black,
            },
            BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Red,
            },
        ],
    };
    let replacement = BannerLayer {
        pattern: BannerPattern::Circle,
        color: DyeColor::Blue,
    };
    let replaced = design.with_layer_replaced(Some(0), replacement);
    assert_eq!(replaced.layers.len(), 2);
    assert_eq!(replaced.layers[0], replacement);
    assert_eq!(replaced.layers[1], design.layers[1]);
    let appended = design.with_layer_replaced(None, replacement);
    assert_eq!(appended.layers.len(), 3);
    assert_eq!(appended.layers[2], replacement);
    assert_eq!(
        design
            .with_layer_replaced(Some(9), replacement)
            .layers
            .len(),
        3
    );
    assert!(
        design
            .with_layer_replaced(Some(0), replacement)
            .layer_count()
            <= MAX_BANNER_LAYERS
    );
}

#[test]
fn serde_matches_the_design_json_field_names() {
    let design = BannerDesign {
        base_color: DyeColor::LightBlue,
        layers: vec![BannerLayer {
            pattern: BannerPattern::StripeBottom,
            color: DyeColor::Red,
        }],
    };
    let text = serde_json::to_string(&design).unwrap();
    assert_eq!(
        text,
        r#"{"baseColor":"light_blue","layers":[{"pattern":"stripe_bottom","color":"red"}]}"#
    );
    assert_eq!(serde_json::from_str::<BannerDesign>(&text).unwrap(), design);
}
