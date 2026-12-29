// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn all_three_locales_distinguish_armour_templates_and_music_discs() {
    let items = Items::load().unwrap();
    let names = items.names.as_ref().unwrap();
    for other in [&names.zh_cn, &names.zh_tw] {
        assert_eq!(names.en_us.len(), other.len());
        for key in names.en_us.keys() {
            assert!(
                other.get(key).is_some_and(|value| !value.is_empty()),
                "{key}"
            );
        }
    }
    for (lang, pattern, diamond) in [
        ("en-US", "Wayfinder Armor Trim", "Diamond"),
        ("zh-CN", "向导盔甲纹饰", "钻石"),
        ("zh-TW", "嚮導盔甲紋樣", "鑽石"),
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
