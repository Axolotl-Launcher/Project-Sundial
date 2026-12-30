// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use axlauncher_lab_minecraft::{ItemInfo, LoadedVersionResources, VanillaTags};

use crate::identifier::ItemRef;
use crate::model::{CustomItem, CustomTag, SlotValue};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSlot {
    pub reference: ItemRef,
    pub is_tag: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SlotContext {
    items_by_id: HashMap<String, ItemInfo>,
    custom_items: HashMap<String, CustomItem>,
    custom_tags: HashMap<String, CustomTag>,
    vanilla_tags: VanillaTags,
}

impl SlotContext {
    // no-trace: in-memory lookup over already loaded version resources.
    pub fn new(
        resources: &LoadedVersionResources,
        custom_items: &[CustomItem],
        custom_tags: &[CustomTag],
    ) -> Self {
        Self::from_parts(
            resources.items.iter().cloned(),
            resources.vanilla_tags.as_ref().clone(),
            custom_items,
            custom_tags,
        )
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn from_parts(
        items: impl IntoIterator<Item = ItemInfo>,
        vanilla_tags: VanillaTags,
        custom_items: &[CustomItem],
        custom_tags: &[CustomTag],
    ) -> Self {
        Self {
            items_by_id: items
                .into_iter()
                .map(|item| (item.id.clone(), item))
                .collect(),
            custom_items: custom_items
                .iter()
                .map(|item| (item.uid.clone(), item.clone()))
                .collect(),
            custom_tags: custom_tags
                .iter()
                .map(|tag| (tag.uid.clone(), tag.clone()))
                .collect(),
            vanilla_tags,
        }
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn empty() -> Self {
        Self::default()
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn item(&self, id: &str) -> Option<&ItemInfo> {
        self.items_by_id.get(id)
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn custom_item(&self, uid: &str) -> Option<&CustomItem> {
        self.custom_items.get(uid)
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn custom_tag(&self, uid: &str) -> Option<&CustomTag> {
        self.custom_tags.get(uid)
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn tag_members(&self, id: &str) -> &[String] {
        self.vanilla_tags.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn vanilla_tag_ids(&self) -> Vec<&str> {
        self.vanilla_tags.keys().map(String::as_str).collect()
    }

    // no-trace: in-memory lookup over already loaded version resources.
    pub fn resolve(&self, value: &SlotValue) -> Option<ResolvedSlot> {
        match value {
            SlotValue::Item { id, .. } => Some(ResolvedSlot {
                reference: ItemRef::parse(id),
                is_tag: false,
            }),
            SlotValue::VanillaTag { id } => Some(ResolvedSlot {
                reference: ItemRef::parse(id),
                is_tag: true,
            }),
            SlotValue::CustomItem { uid, .. } => {
                let item = self.custom_items.get(uid)?;
                Some(ResolvedSlot {
                    reference: ItemRef::parse(&item.id),
                    is_tag: false,
                })
            }
            SlotValue::CustomTag { uid } => {
                let tag = self.custom_tags.get(uid)?;
                Some(ResolvedSlot {
                    reference: ItemRef::parse(&tag.id),
                    is_tag: true,
                })
            }
        }
    }
}
