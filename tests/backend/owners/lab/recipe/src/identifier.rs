// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn parses_namespaced_and_legacy_data_identifiers() {
    let stone = ItemRef::parse("minecraft:stone:1");
    assert_eq!(stone.namespace, "minecraft");
    assert_eq!(stone.id, "stone");
    assert_eq!(stone.data, Some(1));
    assert_eq!(stone.raw_id(), "minecraft:stone");
    assert_eq!(stone.full_id(), "minecraft:stone:1");
}

#[test]
fn defaults_missing_namespace_to_minecraft() {
    let stick = ItemRef::parse("stick");
    assert_eq!(stick.namespace, "minecraft");
    assert_eq!(stick.id, "stick");
    assert_eq!(stick.data, None);
    assert_eq!(stick.full_id(), "minecraft:stick");
}

#[test]
fn keeps_colons_inside_the_path_without_a_numeric_suffix() {
    let custom = ItemRef::parse("mod:group:item");
    assert_eq!(custom.namespace, "mod");
    assert_eq!(custom.id, "group:item");
    assert_eq!(custom.data, None);
}
