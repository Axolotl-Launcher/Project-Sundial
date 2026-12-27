// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Version identifiers and value types shared by every Lab data consumer.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A Java Edition version identifier with bundled item data.
#[allow(
    non_camel_case_types,
    reason = "Minecraft version ids keep their dotted release numbers"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JavaVersionId {
    V1_12,
    V1_13,
    V1_14,
    V1_15,
    V1_16,
    V1_17,
    V1_18,
    V1_19,
    V1_20,
    V1_21,
    V1_21_2,
    V1_21_4,
    V1_21_5,
    V1_21_6,
    V1_21_7,
    V1_21_9,
    V1_21_11,
    V26_1,
    V26_2,
    V26_3,
}

/// A datapack format version; later releases split resource and data versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormatVersion {
    Single(u32),
    Split(u32, u32),
}

/// Per-version datapack metadata used by recipe and command generators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JavaVersionMeta {
    pub id: JavaVersionId,
    pub pack_format: Option<PackFormatVersion>,
    pub recipe_dir: Option<&'static str>,
    pub tag_dir: Option<&'static str>,
    pub has_vanilla_tags: bool,
}

/// An item entry from a version manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub id: String,
    pub name: String,
    pub texture: Option<String>,
}

/// Vanilla item tags keyed by tag id.
pub type VanillaTags = BTreeMap<String, Vec<String>>;

/// The item manifests and vanilla tags resolved for one version.
#[derive(Clone, Debug)]
pub struct LoadedVersionResources {
    pub version: JavaVersionId,
    pub items: Arc<[ItemInfo]>,
    items_by_id: HashMap<String, usize>,
    pub vanilla_tags: Arc<VanillaTags>,
}

impl LoadedVersionResources {
    pub(crate) fn new(
        version: JavaVersionId,
        items: Arc<[ItemInfo]>,
        vanilla_tags: Arc<VanillaTags>,
    ) -> Self {
        let items_by_id = items
            .iter()
            .enumerate()
            .map(|(index, item)| (item.id.clone(), index))
            .collect();
        Self {
            version,
            items,
            items_by_id,
            vanilla_tags,
        }
    }

    /// The item with this namespaced id, when the version manifest lists it.
    pub fn item(&self, id: &str) -> Option<&ItemInfo> {
        let index = *self.items_by_id.get(id)?;
        self.items.get(index)
    }

    /// The members of a vanilla item tag.
    pub fn tag(&self, id: &str) -> Option<&[String]> {
        self.vanilla_tags.get(id).map(Vec::as_slice)
    }
}
