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

impl JavaVersionId {
    /// Every bundled version, newest first.
    pub const ALL: [Self; 20] = [
        Self::V26_3,
        Self::V26_2,
        Self::V26_1,
        Self::V1_21_11,
        Self::V1_21_9,
        Self::V1_21_7,
        Self::V1_21_6,
        Self::V1_21_5,
        Self::V1_21_4,
        Self::V1_21_2,
        Self::V1_21,
        Self::V1_20,
        Self::V1_19,
        Self::V1_18,
        Self::V1_17,
        Self::V1_16,
        Self::V1_15,
        Self::V1_14,
        Self::V1_13,
        Self::V1_12,
    ];

    /// The identifier as it appears in asset file names and user interfaces.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1_12 => "1.12",
            Self::V1_13 => "1.13",
            Self::V1_14 => "1.14",
            Self::V1_15 => "1.15",
            Self::V1_16 => "1.16",
            Self::V1_17 => "1.17",
            Self::V1_18 => "1.18",
            Self::V1_19 => "1.19",
            Self::V1_20 => "1.20",
            Self::V1_21 => "1.21",
            Self::V1_21_2 => "1.21.2",
            Self::V1_21_4 => "1.21.4",
            Self::V1_21_5 => "1.21.5",
            Self::V1_21_6 => "1.21.6",
            Self::V1_21_7 => "1.21.7",
            Self::V1_21_9 => "1.21.9",
            Self::V1_21_11 => "1.21.11",
            Self::V26_1 => "26.1",
            Self::V26_2 => "26.2",
            Self::V26_3 => "26.3",
        }
    }

    /// Parses a version identifier, rejecting values without bundled data.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|version| version.as_str() == value)
    }

    /// Datapack metadata for this version.
    pub const fn meta(self) -> JavaVersionMeta {
        let (recipe_dir, tag_dir) = self.directories();
        JavaVersionMeta {
            id: self,
            pack_format: self.pack_format(),
            recipe_dir,
            tag_dir,
            has_vanilla_tags: !matches!(self, Self::V1_12 | Self::V1_13),
        }
    }

    const fn pack_format(self) -> Option<PackFormatVersion> {
        match self {
            Self::V1_12 => None,
            Self::V1_13 | Self::V1_14 => Some(PackFormatVersion::Single(4)),
            Self::V1_15 => Some(PackFormatVersion::Single(5)),
            Self::V1_16 => Some(PackFormatVersion::Single(6)),
            Self::V1_17 => Some(PackFormatVersion::Single(7)),
            Self::V1_18 => Some(PackFormatVersion::Single(9)),
            Self::V1_19 => Some(PackFormatVersion::Single(12)),
            Self::V1_20 => Some(PackFormatVersion::Single(15)),
            Self::V1_21 => Some(PackFormatVersion::Single(48)),
            Self::V1_21_2 => Some(PackFormatVersion::Single(57)),
            Self::V1_21_4 => Some(PackFormatVersion::Single(61)),
            Self::V1_21_5 => Some(PackFormatVersion::Single(71)),
            Self::V1_21_6 => Some(PackFormatVersion::Single(80)),
            Self::V1_21_7 => Some(PackFormatVersion::Single(81)),
            Self::V1_21_9 => Some(PackFormatVersion::Split(88, 0)),
            Self::V1_21_11 => Some(PackFormatVersion::Split(94, 1)),
            Self::V26_1 => Some(PackFormatVersion::Split(101, 1)),
            Self::V26_2 => Some(PackFormatVersion::Split(107, 1)),
            Self::V26_3 => Some(PackFormatVersion::Split(121, 0)),
        }
    }

    const fn directories(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Self::V1_12 => (None, None),
            Self::V1_13
            | Self::V1_14
            | Self::V1_15
            | Self::V1_16
            | Self::V1_17
            | Self::V1_18
            | Self::V1_19
            | Self::V1_20 => (Some("recipes"), Some("tags/items")),
            Self::V1_21
            | Self::V1_21_2
            | Self::V1_21_4
            | Self::V1_21_5
            | Self::V1_21_6
            | Self::V1_21_7
            | Self::V1_21_9
            | Self::V1_21_11
            | Self::V26_1
            | Self::V26_2
            | Self::V26_3 => (Some("recipe"), Some("tags/item")),
        }
    }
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
