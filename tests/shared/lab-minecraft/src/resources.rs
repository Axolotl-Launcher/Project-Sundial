use super::*;
use crate::bundle::unpack_into;
use crate::types::JavaVersionId;
use crate::versions::LATEST_JAVA_VERSION;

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
        .load_version_resources(JavaVersionId::V26_3)
        .expect("latest resources");
    assert_eq!(latest.version, JavaVersionId::V26_3);
    let dirt = latest.item("minecraft:dirt").expect("dirt item");
    assert_eq!(dirt.name, "Dirt");
    assert!(dirt.texture.is_some());
    assert!(latest.item("minecraft:not_an_item").is_none());
    let logs = latest.tag("minecraft:logs").expect("logs tag");
    assert!(logs.iter().any(|id| id == "minecraft:oak_log"));

    let legacy = resources
        .load_version_resources(JavaVersionId::V1_12)
        .expect("legacy resources");
    assert!(legacy.vanilla_tags.is_empty());
    assert!(legacy.item("minecraft:stone").is_some());
}

#[test]
fn atlas_layout_and_icon_crops_match_the_manifest() {
    let (_root, resources) = extracted();
    let atlas = resources.atlas_image().expect("atlas image");
    assert_eq!((atlas.width(), atlas.height()), (2_048, 1_440));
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
    assert_eq!(
        (pixels.width(), pixels.height()),
        (rect[2].round() as u32, rect[3].round() as u32)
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
fn a_missing_manifest_is_reported() {
    let root = tempfile::tempdir().expect("temp dir");
    let resources = Resources::open(root.path());
    let error = resources
        .items(JavaVersionId::V26_3)
        .expect_err("missing items file must fail");
    assert!(error.to_string().contains("No item manifest for 26.3"));
}
