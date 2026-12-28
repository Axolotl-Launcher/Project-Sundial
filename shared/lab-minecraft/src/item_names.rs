// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Vanilla localization lookups for item, potion, enchantment and effect names.

use std::collections::HashMap;

use serde::Deserialize;

/// Which vanilla registry an attribute name comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeCategory {
    Enchantment,
    Effect,
}

/// The English, Simplified Chinese and Traditional Chinese strings from the
/// bundled vanilla language files.
#[derive(Clone, Debug, Deserialize)]
pub struct NameIndex {
    en_us: HashMap<String, String>,
    zh_cn: HashMap<String, String>,
    #[serde(default)]
    zh_tw: HashMap<String, String>,
}

impl NameIndex {
    fn preferred_table(&self, locale: &str) -> &HashMap<String, String> {
        let normalized = locale.to_ascii_lowercase().replace('_', "-");
        match normalized.as_str() {
            "zh" | "zh-cn" | "zh-hans" | "zh-sg" => &self.zh_cn,
            "zh-tw" | "zh-hant" => &self.zh_tw,
            _ => &self.en_us,
        }
    }

    fn lookup(&self, key: &str, locale: &str) -> Option<&str> {
        self.preferred_table(locale)
            .get(key)
            .or_else(|| self.en_us.get(key))
            .map(String::as_str)
    }

    fn contains(&self, key: &str) -> bool {
        self.en_us.contains_key(key) || self.zh_cn.contains_key(key) || self.zh_tw.contains_key(key)
    }

    /// A raw translation key, falling back to English.
    pub fn translate(&self, key: &str, locale: &str) -> Option<String> {
        self.lookup(key, locale).map(str::to_owned)
    }

    /// The localized name of an item id, falling back to `readable` and then the id itself.
    pub fn resolve_item_name(&self, id: &str, locale: &str, readable: &str) -> String {
        let fallback = if readable.is_empty() { id } else { readable };
        let Some(key) = self.translation_key(id) else {
            return fallback.to_owned();
        };
        self.lookup(&key, locale).unwrap_or(fallback).to_owned()
    }

    /// The localized name of a potion id, falling back to the id itself.
    pub fn resolve_potion_name(&self, id: &str, locale: &str) -> String {
        let key = format!(
            "item.minecraft.potion.effect.{}",
            id.replacen("minecraft:", "", 1)
        );
        self.lookup(&key, locale).unwrap_or(id).to_owned()
    }

    /// The localized enchantment or status effect name, when the index has one.
    pub fn attribute_name(
        &self,
        category: AttributeCategory,
        id: &str,
        locale: &str,
    ) -> Option<String> {
        let normalized = if id.contains(':') {
            id.to_owned()
        } else {
            format!("minecraft:{id}")
        };
        let path = normalized.strip_prefix("minecraft:")?;
        if path.is_empty()
            || !path
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return None;
        }
        let path = match (category, path) {
            (AttributeCategory::Enchantment, "curse_of_binding") => "binding_curse",
            (AttributeCategory::Enchantment, "curse_of_vanishing") => "vanishing_curse",
            _ => path,
        };
        let prefix = match category {
            AttributeCategory::Enchantment => "enchantment",
            AttributeCategory::Effect => "effect",
        };
        self.lookup(&format!("{prefix}.minecraft.{path}"), locale)
            .map(str::to_owned)
    }

    /// The English numeral for an enchantment level, falling back to the number.
    pub fn enchantment_level(&self, level: u32) -> String {
        self.en_us
            .get(&format!("enchantment.level.{level}"))
            .cloned()
            .unwrap_or_else(|| level.to_string())
    }

    fn translation_key(&self, id: &str) -> Option<String> {
        let normalized = id.trim().to_lowercase();
        let namespaced = if normalized.contains(':') {
            normalized
        } else {
            format!("minecraft:{normalized}")
        };
        let path = namespaced.strip_prefix("minecraft:")?;
        if path.is_empty() {
            return None;
        }
        if namespaced.rsplit_once(':').is_some_and(|(_, suffix)| {
            !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
        }) {
            return None;
        }
        let block_key = format!("block.minecraft.{path}");
        if self.contains(&block_key) {
            return Some(block_key);
        }
        let item_key = format!("item.minecraft.{path}");
        self.contains(&item_key).then_some(item_key)
    }
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/item_names.rs"]
mod tests;
