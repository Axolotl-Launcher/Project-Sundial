// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::banner_designer::{
    BANNER_PATTERN_CATEGORIES, BANNER_PRESETS, BannerPatternCategory, PRESET_SECTIONS,
    patterns_in_category,
};

#[test]
fn every_banner_message_key_exists_in_the_english_and_chinese_catalogs() {
    let mut keys = Vec::new();
    keys.extend(DyeColor::ALL.into_iter().map(color_key));
    keys.extend(BANNER_PATTERN_CATEGORIES.into_iter().map(category_key));
    keys.extend(PRESET_SECTIONS.into_iter().map(preset_section_key));
    for category in BANNER_PATTERN_CATEGORIES {
        for pattern in patterns_in_category(category) {
            keys.push(pattern_key(pattern));
        }
    }
    for preset in BANNER_PRESETS {
        if preset.label.is_none() {
            keys.push(preset_name_key(preset.id).expect("named preset has a key"));
        }
    }
    for item in [
        "minecraft:bordure_indented_banner_pattern",
        "minecraft:field_masoned_banner_pattern",
        "minecraft:creeper_banner_pattern",
        "minecraft:skull_banner_pattern",
        "minecraft:flower_banner_pattern",
        "minecraft:mojang_banner_pattern",
        "minecraft:globe_banner_pattern",
        "minecraft:piglin_banner_pattern",
        "minecraft:flow_banner_pattern",
        "minecraft:guster_banner_pattern",
    ] {
        keys.push(pattern_item_key(item).expect("pattern item has a key"));
    }
    for locale in ["en-US", "zh-CN", "zh-TW"] {
        for key in &keys {
            let key = *key;
            let text = axlauncher_i18n::text(locale, key);
            assert_ne!(text, key, "{locale} is missing {key}");
            assert!(!text.is_empty(), "{locale} has an empty {key}");
        }
    }
    assert_eq!(preset_name_key("letter-upper-a"), None);
    assert!(keys.contains(&"banner-designer.pattern.stripe-bottom"));
    assert_eq!(
        category_key(BannerPatternCategory::Icons),
        "banner-designer.pattern-category.icons"
    );
}
