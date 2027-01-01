// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn index() -> NameIndex {
    serde_json::from_str(
        r#"{
            "en_us": {
                "block.minecraft.dirt": "Dirt",
                "block.minecraft.stone": "Stone",
                "item.minecraft.diamond": "Diamond",
                "item.minecraft.potion.effect.healing": "Potion of Healing",
                "enchantment.minecraft.sharpness": "Sharpness",
                "enchantment.minecraft.binding_curse": "Curse of Binding",
                "effect.minecraft.speed": "Speed",
                "enchantment.level.1": "I",
                "only.english": "English only"
            },
            "zh_cn": {
                "block.minecraft.dirt": "泥土",
                "item.minecraft.diamond": "钻石",
                "item.minecraft.potion.effect.healing": "治疗药水",
                "enchantment.minecraft.sharpness": "锋利",
                "effect.minecraft.speed": "速度"
            },
            "zh_tw": {
                "item.minecraft.diamond": "鑽石",
                "item.minecraft.potion.effect.healing": "治療藥水",
                "enchantment.minecraft.sharpness": "鋒利"
            }
        }"#,
    )
    .expect("valid test index")
}

#[test]
fn item_names_prefer_the_locale_and_fall_back_to_readable() {
    let index = index();
    assert_eq!(index.resolve_item_name("dirt", "en-US", "Fallback"), "Dirt");
    assert_eq!(
        index.resolve_item_name("minecraft:dirt", "zh-CN", "Fallback"),
        "泥土"
    );
    assert_eq!(
        index.resolve_item_name("diamond", "zh-TW", "Fallback"),
        "鑽石"
    );
    assert_eq!(
        index.resolve_item_name("diamond", "zh-Hant", "Fallback"),
        "鑽石"
    );
    assert_eq!(
        index.resolve_item_name("diamond", "zh-Hans", "Fallback"),
        "钻石"
    );
    assert_eq!(
        index.resolve_item_name("diamond", "ZH_cn", "Fallback"),
        "钻石"
    );
    assert_eq!(index.resolve_item_name("dirt", "zh-TW", "Fallback"), "Dirt");
    assert_eq!(
        index.resolve_item_name("unknown:thing", "en-US", "Fallback"),
        "Fallback"
    );
    assert_eq!(
        index.resolve_item_name("unknown:thing", "en-US", ""),
        "unknown:thing"
    );
    assert_eq!(
        index.resolve_item_name("minecraft:dirt:0", "en-US", "Fallback"),
        "Fallback"
    );
    assert_eq!(
        index.resolve_item_name("minecraft:dirt:0", "en-US", ""),
        "minecraft:dirt:0"
    );
}

#[test]
fn potion_and_attribute_names_resolve_aliases_and_fallbacks() {
    let index = index();
    assert_eq!(
        index.resolve_potion_name("minecraft:healing", "zh-CN"),
        "治疗药水"
    );
    assert_eq!(
        index.resolve_potion_name("minecraft:missing", "en-US"),
        "minecraft:missing"
    );
    assert_eq!(
        index.attribute_name(AttributeCategory::Enchantment, "sharpness", "zh-CN"),
        Some("锋利".to_owned())
    );
    assert_eq!(
        index.attribute_name(
            AttributeCategory::Enchantment,
            "minecraft:curse_of_binding",
            "en-US"
        ),
        Some("Curse of Binding".to_owned())
    );
    assert_eq!(
        index.attribute_name(AttributeCategory::Effect, "speed", "en-US"),
        Some("Speed".to_owned())
    );
    assert_eq!(
        index.attribute_name(AttributeCategory::Enchantment, "Sharpness", "en-US"),
        None
    );
    assert_eq!(index.enchantment_level(1), "I");
    assert_eq!(index.enchantment_level(9), "9");
}

#[test]
fn raw_translation_keys_fall_back_to_english() {
    let index = index();
    assert_eq!(
        index.translate("block.minecraft.dirt", "zh-CN"),
        Some("泥土".to_owned())
    );
    assert_eq!(
        index.translate("only.english", "zh-CN"),
        Some("English only".to_owned())
    );
    assert_eq!(
        index.translate("item.minecraft.diamond", "zh-TW"),
        Some("鑽石".to_owned())
    );
    assert_eq!(index.translate("missing.key", "en-US"), None);
}

#[test]
fn real_bundle_name_index_covers_english_simplified_and_traditional_chinese() {
    let root = tempfile::tempdir().expect("temp dir");
    crate::unpack_into(root.path()).expect("unpack bundle");
    let bytes =
        crate::read_verified(root.path(), "vanilla/item-name-index.json").expect("name index file");
    let index: NameIndex = serde_json::from_slice(&bytes).expect("valid name index");
    assert_eq!(index.en_us.len(), index.zh_cn.len());
    for (key, value) in &index.en_us {
        assert!(
            index
                .zh_cn
                .get(key)
                .is_some_and(|translated| !translated.is_empty()),
            "{key} (en: {value})"
        );
    }
    assert!(!index.zh_tw.is_empty());
    assert_eq!(
        index.translate("block.minecraft.chiseled_soulshale", "zh-TW"),
        Some("浮雕靈魂頁岩".to_owned())
    );
}
