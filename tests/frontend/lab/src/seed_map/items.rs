// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn supported_locales_distinguish_armour_templates_and_music_discs() {
    let directory = tempfile::tempdir().unwrap();
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())
        .unwrap()
        .into();
    let items = Items::load(&root).unwrap();
    for (lang, pattern, diamond) in [
        ("en-US", "Wayfinder Armor Trim", "Diamond"),
        ("zh-CN", "向导盔甲纹饰", "钻石"),
    ] {
        let template = "minecraft:wayfinder_armor_trim_smithing_template";
        assert_eq!(items.variant(template, lang).as_deref(), Some(pattern));
        assert_eq!(items.name("diamond", lang), diamond);
        assert!(items.variant("diamond", lang).is_none());
        for id in ["music_disc_relic", "minecraft:music_disc_flurry"] {
            let title = items.variant(id, lang).unwrap();
            assert!(id.ends_with(&title.split_whitespace().last().unwrap().to_lowercase()));
        }
    }
}
