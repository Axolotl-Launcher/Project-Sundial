// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;

fn sample() -> BannerDesign {
    BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Red,
            },
            BannerLayer {
                pattern: BannerPattern::Flow,
                color: DyeColor::White,
            },
        ],
    }
}

#[test]
fn exports_modern_legacy_and_classic_item_data() {
    let design = sample();
    assert_eq!(
        to_patterns_component(&design),
        r#"[{pattern:"minecraft:border",color:"red"},{pattern:"minecraft:flow",color:"white"}]"#
    );
    assert_eq!(
        to_patterns_component(&BannerDesign::new(DyeColor::White)),
        "[]"
    );
    assert_eq!(
        to_give_command(&design, &BannerCommandOptions::default()),
        r#"/give @p minecraft:blue_banner[minecraft:banner_patterns=[{pattern:"minecraft:border",color:"red"},{pattern:"minecraft:flow",color:"white"}]] 1"#
    );
    assert_eq!(
        to_give_command(
            &BannerDesign::new(DyeColor::White),
            &BannerCommandOptions {
                target: Some(" @a ".into()),
                count: Some(2),
                version: BannerGameVersion::Modern,
            }
        ),
        "/give @a minecraft:white_banner 2"
    );
    assert_eq!(
        to_item_data(&design, BannerGameVersion::ItemNbt),
        r#"{BlockEntityTag:{Base:11b,Patterns:[{Pattern:"bo",Color:14b},{Pattern:"flow",Color:0b}]}}"#
    );
    assert_eq!(
        to_give_command(
            &design,
            &BannerCommandOptions {
                target: None,
                count: Some(2),
                version: BannerGameVersion::ItemNbt,
            }
        ),
        r#"/give @p minecraft:blue_banner{BlockEntityTag:{Base:11b,Patterns:[{Pattern:"bo",Color:14b},{Pattern:"flow",Color:0b}]}} 2"#
    );
    assert_eq!(
        to_give_command(
            &design,
            &BannerCommandOptions {
                target: None,
                count: Some(0),
                version: BannerGameVersion::Classic,
            }
        ),
        r#"/give @p minecraft:banner 1 4 {BlockEntityTag:{Base:4b,Patterns:[{Pattern:"bo",Color:1b},{Pattern:"flow",Color:15b}]}}"#
    );
    assert!(to_item_data(&design, BannerGameVersion::Modern).starts_with('['));
    assert_eq!(
        to_item_data(&BannerDesign::new(DyeColor::Red), BannerGameVersion::Modern),
        ""
    );
}

#[test]
fn unsupported_patterns_depend_on_the_target_version() {
    let design = sample();
    assert!(unsupported_patterns(&design, BannerGameVersion::Modern).is_empty());
    assert_eq!(
        unsupported_patterns(&design, BannerGameVersion::ItemNbt),
        vec![BannerPattern::Flow]
    );
    let globe = BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![BannerLayer {
            pattern: BannerPattern::Globe,
            color: DyeColor::White,
        }],
    };
    assert_eq!(
        unsupported_patterns(&globe, BannerGameVersion::ItemNbt),
        Vec::<BannerPattern>::new()
    );
    assert_eq!(
        unsupported_patterns(&globe, BannerGameVersion::Classic),
        vec![BannerPattern::Globe]
    );
}

#[test]
fn design_json_round_trips_through_the_importer() {
    let design = sample();
    let json = to_design_json(&design);
    assert!(json.contains("\"format\": \"axolotl-banner\""));
    assert!(json.contains("\"baseColor\": \"blue\""));
    assert_eq!(parse_banner_text(&json).unwrap(), design);
    assert_eq!(
        parse_banner_text(&to_design_json(&BannerDesign::new(DyeColor::White))).unwrap(),
        BannerDesign::new(DyeColor::White)
    );
}

#[test]
fn imports_give_commands_components_and_legacy_nbt() {
    let design = sample();
    let modern = to_give_command(&design, &BannerCommandOptions::default());
    assert_eq!(parse_banner_text(&modern).unwrap(), design);
    let legacy = to_give_command(
        &design,
        &BannerCommandOptions {
            target: Some("@a[name=\"a b\"]".into()),
            count: None,
            version: BannerGameVersion::ItemNbt,
        },
    );
    assert_eq!(parse_banner_text(&legacy).unwrap(), design);
    let classic = r#"/give @p minecraft:banner 1 4 {BlockEntityTag:{Base:4b,Patterns:[{Pattern:"bo",Color:1b},{Pattern:"flow",Color:15b}]}}"#;
    assert_eq!(parse_banner_text(classic).unwrap(), design);
    let bare = r#"[minecraft:banner_patterns=[{pattern:"minecraft:border",color:"red"}]]"#;
    assert_eq!(
        parse_banner_text(bare).unwrap(),
        BannerDesign {
            base_color: DyeColor::White,
            layers: vec![BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Red
            }]
        }
    );
    let snbt = r#"{BlockEntityTag:{Base:11b,Patterns:[{Pattern:"bo",Color:14b}]}}"#;
    assert_eq!(
        parse_banner_text(snbt).unwrap(),
        BannerDesign {
            base_color: DyeColor::Blue,
            layers: vec![BannerLayer {
                pattern: BannerPattern::Border,
                color: DyeColor::Red
            }]
        }
    );
    let plain = parse_banner_text("/give @p minecraft:red_banner").unwrap();
    assert_eq!(plain, BannerDesign::new(DyeColor::Red));
    let legacy_plain = parse_banner_text("/give @p minecraft:banner 1 1").unwrap();
    assert_eq!(legacy_plain, BannerDesign::new(DyeColor::Red));
}

#[test]
fn item_nbt_round_trips_globes_and_piglin_short_codes() {
    let design = BannerDesign {
        base_color: DyeColor::Blue,
        layers: vec![
            BannerLayer {
                pattern: BannerPattern::Globe,
                color: DyeColor::White,
            },
            BannerLayer {
                pattern: BannerPattern::Piglin,
                color: DyeColor::Yellow,
            },
        ],
    };
    let data = to_item_data(&design, BannerGameVersion::ItemNbt);
    assert_eq!(
        data,
        r#"{BlockEntityTag:{Base:11b,Patterns:[{Pattern:"glb",Color:0b},{Pattern:"pig",Color:4b}]}}"#
    );
    let command = format!("/give @p minecraft:blue_banner{data} 1");
    assert_eq!(parse_banner_text(&command).unwrap(), design);
    assert_eq!(parse_banner_text(&data).unwrap(), design);
}

#[test]
fn importer_rejects_invalid_and_unrelated_input() {
    let code = |text: &str| parse_banner_text(text).unwrap_err().code;
    assert_eq!(code("   "), BannerParseErrorCode::Empty);
    assert_eq!(code("not a banner"), BannerParseErrorCode::Unsupported);
    assert_eq!(
        code("/give @p minecraft:diamond 1"),
        BannerParseErrorCode::Unsupported
    );
    assert_eq!(
        code(
            r#"/give @p minecraft:white_banner[minecraft:banner_patterns=[{pattern:"minecraft:nope",color:"red"}]] 1"#
        ),
        BannerParseErrorCode::InvalidPattern
    );
    assert_eq!(
        code(
            r#"/give @p minecraft:white_banner[minecraft:banner_patterns=[{pattern:"minecraft:border",color:"nope"}]] 1"#
        ),
        BannerParseErrorCode::InvalidColor
    );
    assert_eq!(
        code(r#"{"baseColor":"nope","layers":[]}"#),
        BannerParseErrorCode::InvalidColor
    );
    assert_eq!(
        code(r#"{BlockEntityTag:{Base:99b,Patterns:[]}}"#),
        BannerParseErrorCode::InvalidColor
    );
    assert_eq!(
        code("{BlockEntityTag:{Base:0b"),
        BannerParseErrorCode::InvalidData
    );
    assert_eq!(code("/give @p"), BannerParseErrorCode::InvalidData);
    assert_eq!(
        code(r#"[minecraft:banner_patterns=[]"#),
        BannerParseErrorCode::InvalidData
    );
    assert_eq!(
        code(r#"[minecraft:banner_patterns=[]] trailing"#),
        BannerParseErrorCode::InvalidData
    );
    assert_eq!(
        code(r#"{BlockEntityTag:{Base:0b,Patterns:[]}} trailing"#),
        BannerParseErrorCode::InvalidData
    );
    assert_eq!(
        parse_banner_text("/give @p minecraft:white_banner[minecraft:banner_patterns=[{pattern:\"minecraft:border\",color:\"red\"}]] 1").unwrap().layers.len(),
        1
    );
    let too_large = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert_eq!(code(&too_large), BannerParseErrorCode::TooLarge);
}

#[test]
fn importer_accepts_legacy_json_shapes_and_clamps_layers() {
    let json = r##"{
        "base": 14,
        "patterns": [
            {"Pattern": "bs", "Color": 0},
            {"pattern": "minecraft:border", "color": "blue"},
            {"pattern": "circle", "color": 15},
            {"pattern": "rhombus", "color": 15},
            {"pattern": "cross", "color": 15},
            {"pattern": "flower", "color": 15},
            {"pattern": "skull", "color": 15}
        ]
    }"##;
    let design = parse_banner_text(json).unwrap();
    assert_eq!(design.base_color, DyeColor::Red);
    assert_eq!(design.layers.len(), MAX_BANNER_LAYERS);
    assert_eq!(design.layers[0].pattern, BannerPattern::StripeBottom);
    assert_eq!(design.layers[1].color, DyeColor::Blue);
}
