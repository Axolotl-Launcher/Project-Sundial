// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn sign_payload() -> NbtCompound {
    let mut front = NbtCompound::new();
    let mut front_messages = NbtList::new();
    for line in ["{\"text\":\"Line one\"}", "{\"text\":\"Line two\"}", "", ""] {
        front_messages.push_tag(line);
    }
    front.put("messages", front_messages);
    front.put("color", "red");
    front.put("has_glowing_text", 1i8);
    let mut back = NbtCompound::new();
    let mut back_messages = NbtList::new();
    back_messages.push_tag("{\"text\":\"Back\"}");
    back.put("messages", back_messages);
    back.put("color", "black");
    back.put("has_glowing_text", 0i8);
    let mut payload = NbtCompound::new();
    payload.put("front_text", front);
    payload.put("back_text", back);
    payload.put("is_waxed", 1i8);
    payload.put("Text1", "{\"text\":\"legacy\"}");
    payload.put("Text2", "");
    payload
}

/// A chest holding one shulker box whose item components hold another
/// item, so the assertions cover nesting several levels deep.
pub(super) fn chest_payload() -> NbtCompound {
    let mut inner_item = NbtCompound::new();
    inner_item.put("id", "minecraft:diamond");
    inner_item.put("count", 5i32);
    let mut component = NbtCompound::new();
    component.put("slot", 0i32);
    component.put("item", inner_item);
    let mut container = NbtList::new();
    container.push_tag(component);
    let mut components = NbtCompound::new();
    components.put("minecraft:container", container);
    let mut shulker = NbtCompound::new();
    shulker.put("Slot", 0i8);
    shulker.put("id", "minecraft:shulker_box");
    shulker.put("count", 1i32);
    shulker.put("components", components);
    let mut items = NbtList::new();
    items.push_tag(shulker);
    let mut payload = NbtCompound::new();
    payload.put("Items", items);
    payload
}

/// A 2x1x1 Litematic region holding an oak sign and a chest.
pub(super) fn sign_litematic_fixture() -> NbtCompound {
    let mut palette = NbtList::new();
    for name in ["minecraft:oak_sign", "minecraft:chest"] {
        palette.push_tag(palette_entry(name));
    }
    let mut sign = vec3(0, 0, 0);
    sign.put("id", "minecraft:oak_sign");
    for (key, value) in sign_payload() {
        sign.put(key, value);
    }
    let mut chest = vec3(1, 0, 0);
    chest.put("id", "minecraft:chest");
    for (key, value) in chest_payload() {
        chest.put(key, value);
    }
    let mut tiles = NbtList::new();
    tiles.push_tag(sign);
    tiles.push_tag(chest);
    let mut region = NbtCompound::new();
    region.put("Position", vec3(4, 6, 8));
    region.put("Size", vec3(2, 1, 1));
    region.put("BlockStatePalette", palette);
    region.put("BlockStates", long_array(pack_litematic_values(&[0, 1], 2)));
    region.put("TileEntities", tiles);
    region.put("Entities", NbtList::new());
    let mut regions = NbtCompound::new();
    regions.put("Signs", region);
    let mut root = NbtCompound::new();
    root.put("Version", 7i32);
    root.put("SubVersion", 1i32);
    root.put("MinecraftDataVersion", 5005i32);
    root.put("Regions", regions);
    root
}

/// A version 2 Sponge schematic with the same sign and chest, whose
/// entries keep the payload flat next to `Pos` and `Id`.
pub(super) fn sign_sponge_v2_fixture() -> NbtCompound {
    let mut palette = NbtCompound::new();
    palette.put("minecraft:oak_sign", 0i32);
    palette.put("minecraft:chest", 1i32);
    let mut sign = NbtCompound::new();
    sign.put("Pos", int_array(vec![0, 0, 0]));
    sign.put("Id", "minecraft:oak_sign");
    for (key, value) in sign_payload() {
        sign.put(key, value);
    }
    let mut chest = NbtCompound::new();
    chest.put("Pos", int_array(vec![1, 0, 0]));
    chest.put("Id", "minecraft:chest");
    for (key, value) in chest_payload() {
        chest.put(key, value);
    }
    let mut block_entities = NbtList::new();
    block_entities.push_tag(sign);
    block_entities.push_tag(chest);
    let mut root = NbtCompound::new();
    root.put("Version", 2i32);
    root.put("DataVersion", 3700i32);
    root.put("Width", 2i16);
    root.put("Height", 1i16);
    root.put("Length", 1i16);
    root.put("Offset", int_array(vec![4, 6, 8]));
    root.put("Palette", palette);
    root.put("BlockData", byte_array(vec![0, 1]));
    root.put("BlockEntities", block_entities);
    root.put("Entities", NbtList::new());
    root
}

pub(super) fn list_strings(list: &NbtList) -> Vec<String> {
    list.iter()
        .filter_map(|tag| match tag {
            NbtTag::String(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// Finds a block entity by id in either layout: Litematic keeps the id in
/// a lowercase `id` field, a Sponge entry uses a capitalised `Id`.
pub(super) fn find_tile<'a>(list: &'a NbtList, id: &str) -> &'a NbtCompound {
    list.iter()
        .filter_map(|tag| match tag {
            NbtTag::Compound(compound) => Some(compound),
            _ => None,
        })
        .find(|compound| {
            ["id", "Id"]
                .into_iter()
                .any(|key| compound.text(key).map(|value| value == id).unwrap_or(false))
        })
        .unwrap_or_else(|| panic!("missing block entity {id}"))
}

pub(super) fn assert_sign_payload(sign: &NbtCompound) {
    let front = sign.compound("front_text").unwrap();
    assert_eq!(front.text("color").unwrap(), "red");
    assert_eq!(front.byte("has_glowing_text").unwrap(), 1);
    assert_eq!(
        list_strings(front.list("messages").unwrap()),
        vec!["{\"text\":\"Line one\"}", "{\"text\":\"Line two\"}", "", ""]
    );
    let back = sign.compound("back_text").unwrap();
    assert_eq!(
        list_strings(back.list("messages").unwrap()),
        vec!["{\"text\":\"Back\"}"]
    );
    assert_eq!(sign.byte("is_waxed").unwrap(), 1);
    assert_eq!(sign.text("Text1").unwrap(), "{\"text\":\"legacy\"}");
    assert_eq!(sign.text("Text2").unwrap(), "");
}

pub(super) fn assert_chest_payload(chest: &NbtCompound) {
    let items = chest.list("Items").unwrap();
    assert_eq!(items.len(), 1);
    let shulker = list_compound(items, 0);
    assert_eq!(shulker.text("id").unwrap(), "minecraft:shulker_box");
    assert_eq!(shulker.int("count").unwrap(), 1);
    let container = shulker
        .compound("components")
        .unwrap()
        .list("minecraft:container")
        .unwrap();
    assert_eq!(container.len(), 1);
    let entry = list_compound(container, 0);
    assert_eq!(entry.int("slot").unwrap(), 0);
    let inner = entry.compound("item").unwrap();
    assert_eq!(inner.text("id").unwrap(), "minecraft:diamond");
    assert_eq!(inner.int("count").unwrap(), 5);
}
