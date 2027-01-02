// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::bundle::unpack_into;
use crate::types::JavaVersionId;
use crate::versions::LATEST_JAVA_VERSION;
use crate::{TEXTURE_ATLAS_HEIGHT, TEXTURE_ATLAS_WIDTH};
use std::fs;

fn extracted() -> (tempfile::TempDir, Resources) {
    let root = tempfile::tempdir().expect("temp dir");
    unpack_into(root.path()).expect("unpack bundle");
    let resources = Resources::open(root.path());
    (root, resources)
}

#[test]
fn version_resources_include_items_and_optional_tags() {
    let (_root, resources) = extracted();
    let latest = resources
        .load_version_resources(JavaVersionId::V26p4)
        .expect("latest resources");
    assert_eq!(latest.version, JavaVersionId::V26p4);
    let ice = latest.item("minecraft:ice_ball").expect("Java 26.4 item");
    assert_eq!(ice.name, "Ice Ball");
    assert!(latest.item("minecraft:frosted_ice").is_none());
    assert!(latest.tag("minecraft:jukebox_containers").is_some());
    let previous = resources
        .load_version_resources(JavaVersionId::V26p3)
        .unwrap();
    assert!(previous.item("minecraft:ice_ball").is_none());
    assert!(previous.tag("minecraft:jukebox_containers").is_none());
    let dirt = latest.item("minecraft:dirt").expect("dirt item");
    assert_eq!(dirt.name, "Dirt");
    assert!(dirt.texture.is_some());
    assert!(latest.item("minecraft:netherite_ingot").is_some());
    assert!(latest.item("minecraft:not_an_item").is_none());
    let logs = latest.tag("minecraft:logs").expect("logs tag");
    assert!(logs.iter().any(|id| id == "minecraft:oak_log"));

    let legacy = resources
        .load_version_resources(JavaVersionId::V1p12)
        .expect("legacy resources");
    assert!(legacy.vanilla_tags.is_empty());
    assert!(legacy.item("minecraft:stone").is_some());
    assert!(legacy.item("minecraft:netherite_ingot").is_none());
}

#[test]
fn required_tag_files_must_exist() {
    let (root, resources) = extracted();
    fs::remove_file(root.path().join("tags/1.21.json")).expect("remove tags file");
    let error = resources
        .vanilla_tags(JavaVersionId::V1p21)
        .expect_err("required tags must fail when missing");
    assert!(error.to_string().contains("missing vanilla tags for 1.21"));
    let legacy = resources
        .vanilla_tags(JavaVersionId::V1p12)
        .expect("versions without tags yield an empty map");
    assert!(legacy.is_empty());
}

#[test]
fn atlas_layout_and_icon_crops_match_the_manifest() {
    let (_root, resources) = extracted();
    let atlas = resources.atlas_image().expect("atlas image");
    assert_eq!(
        (atlas.width(), atlas.height()),
        (TEXTURE_ATLAS_WIDTH, TEXTURE_ATLAS_HEIGHT)
    );
    let items = resources.items(LATEST_JAVA_VERSION).expect("latest items");
    let dirt = items
        .iter()
        .find(|item| item.id == "minecraft:dirt")
        .expect("dirt item");
    let texture = dirt.texture.as_deref().expect("dirt texture");
    let rect = resources.icon_rect(texture).expect("dirt atlas rect");
    let pixels = resources
        .item_icon_pixels("minecraft:dirt")
        .expect("dirt pixels");
    let expected = image::imageops::crop_imm(
        &atlas,
        rect[0].round() as u32,
        rect[1].round() as u32,
        rect[2].round() as u32,
        rect[3].round() as u32,
    )
    .to_image();
    assert_eq!(pixels, expected);
    let icons = resources
        .item_icons(LATEST_JAVA_VERSION)
        .expect("item icons");
    assert_eq!(
        icons.get("minecraft:dirt").map(|icon| icon.as_raw()),
        Some(pixels.as_raw())
    );
    assert!(
        resources
            .item_icon_pixels("minecraft:not_an_item")
            .is_none()
    );
}

#[test]
fn names_and_vanilla_lists_come_from_the_bundle() {
    let (_root, resources) = extracted();
    assert_eq!(
        resources
            .resolve_recipe_item_name("minecraft:stone", "zh-CN", "")
            .expect("stone name"),
        "石头"
    );
    assert_eq!(
        resources
            .resolve_recipe_potion_name("minecraft:healing", "en-US")
            .expect("potion name"),
        "Potion of Healing"
    );
    assert_eq!(
        resources
            .resolve_minecraft_attribute_name(
                crate::AttributeCategory::Enchantment,
                "sharpness",
                "en-US"
            )
            .expect("attribute lookup"),
        Some("Sharpness".to_owned())
    );
    assert_eq!(
        resources
            .minecraft_enchantment_level(1)
            .expect("level numeral"),
        "I"
    );
    let potions = resources.potion_ids().expect("potion ids");
    assert!(potions.iter().any(|id| id == "minecraft:healing"));
    let items = resources.potion_items().expect("potion items");
    let awkward = items
        .iter()
        .find(|item| item.potion == "minecraft:awkward")
        .expect("awkward potion item");
    assert_eq!(awkward.id, "minecraft:lingering_potion");
    assert!(awkward.texture.is_some());
}

#[test]
fn real_bundle_carries_traditional_chinese_names() {
    let (_root, resources) = extracted();
    assert_eq!(
        resources
            .resolve_recipe_item_name("minecraft:chiseled_soulshale", "zh-TW", "")
            .expect("zh-TW item name"),
        "浮雕靈魂頁岩"
    );
    assert_eq!(
        resources
            .resolve_recipe_item_name("minecraft:chiseled_soulshale", "zh-CN", "")
            .expect("zh-CN item name"),
        "雕纹灵魂页岩"
    );
    assert_eq!(
        resources
            .translate("item.minecraft.music_disc_flurry", "zh-TW")
            .as_deref(),
        Some("唱片")
    );
}

#[test]
fn failed_loads_can_retry_after_the_file_is_restored() {
    let (root, resources) = extracted();
    let potions = root.path().join("vanilla/potions.json");
    let original = fs::read(&potions).expect("read potions");
    fs::remove_file(&potions).expect("remove potions");
    assert!(resources.potion_ids().is_err());
    fs::write(&potions, &original).expect("restore potions");
    let ids = resources.potion_ids().expect("retry succeeds");
    assert!(ids.iter().any(|id| id == "minecraft:healing"));
}

#[test]
fn a_missing_manifest_is_reported() {
    let root = tempfile::tempdir().expect("temp dir");
    let resources = Resources::open(root.path());
    let error = resources
        .items(JavaVersionId::V26p3)
        .expect_err("missing items file must fail");
    assert!(error.to_string().contains("No item manifest for 26.3"));
}

#[test]
fn java_26_4_resources_include_translated_items_tags_and_freezing_potions() {
    let (_root, resources) = extracted();
    let version = resources
        .load_version_resources(JavaVersionId::V26p4)
        .unwrap();
    let atlas = resources.atlas_layout().unwrap();
    assert_eq!(version.items.len(), 1_685);
    assert_eq!(version.vanilla_tags.len(), 241);
    for item in version.iter_items() {
        assert!(
            item.texture
                .as_ref()
                .is_some_and(|key| atlas.contains_key(key)),
            "{}",
            item.id
        );
    }
    assert!(
        version
            .vanilla_tags
            .values()
            .flatten()
            .all(|id| !id.starts_with('#'))
    );
    assert_eq!(
        resources
            .resolve_recipe_item_name("minecraft:ice_crystal", "zh-CN", "")
            .unwrap(),
        "冰晶"
    );
    assert_eq!(
        resources
            .resolve_recipe_potion_name("minecraft:freezing", "zh-CN")
            .unwrap(),
        "冰冻药水"
    );
    let items = resources.potion_items().unwrap();
    for potion in ["minecraft:freezing", "minecraft:long_freezing"] {
        assert!(
            resources
                .potion_ids()
                .unwrap()
                .iter()
                .any(|id| id == potion)
        );
        let variants: Vec<_> = items.iter().filter(|row| row.potion == potion).collect();
        assert_eq!(variants.len(), 4);
        for row in variants {
            assert!(
                row.texture
                    .as_ref()
                    .is_some_and(|key| atlas.contains_key(key))
            );
        }
    }
}
