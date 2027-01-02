// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JavaVersionId {
    V1p12,
    V1p13,
    V1p14,
    V1p15,
    V1p16,
    V1p17,
    V1p18,
    V1p19,
    V1p20,
    V1p21,
    V1p21_2,
    V1p21_4,
    V1p21_5,
    V1p21_6,
    V1p21_7,
    V1p21_9,
    V1p21_11,
    V26p1,
    V26p2,
    V26p3,
    V26p4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormatVersion {
    Single(u32),
    MajorMinor { major: u32, minor: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JavaVersionMeta {
    pub id: JavaVersionId,
    pub pack_format: Option<PackFormatVersion>,
    pub recipe_dir: Option<&'static str>,
    pub tag_dir: Option<&'static str>,
    pub has_vanilla_tags: bool,
}

impl JavaVersionId {
    pub const ALL: [Self; 21] = [
        Self::V26p4,
        Self::V26p3,
        Self::V26p2,
        Self::V26p1,
        Self::V1p21_11,
        Self::V1p21_9,
        Self::V1p21_7,
        Self::V1p21_6,
        Self::V1p21_5,
        Self::V1p21_4,
        Self::V1p21_2,
        Self::V1p21,
        Self::V1p20,
        Self::V1p19,
        Self::V1p18,
        Self::V1p17,
        Self::V1p16,
        Self::V1p15,
        Self::V1p14,
        Self::V1p13,
        Self::V1p12,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1p12 => "1.12",
            Self::V1p13 => "1.13",
            Self::V1p14 => "1.14",
            Self::V1p15 => "1.15",
            Self::V1p16 => "1.16",
            Self::V1p17 => "1.17",
            Self::V1p18 => "1.18",
            Self::V1p19 => "1.19",
            Self::V1p20 => "1.20",
            Self::V1p21 => "1.21",
            Self::V1p21_2 => "1.21.2",
            Self::V1p21_4 => "1.21.4",
            Self::V1p21_5 => "1.21.5",
            Self::V1p21_6 => "1.21.6",
            Self::V1p21_7 => "1.21.7",
            Self::V1p21_9 => "1.21.9",
            Self::V1p21_11 => "1.21.11",
            Self::V26p1 => "26.1",
            Self::V26p2 => "26.2",
            Self::V26p3 => "26.3",
            Self::V26p4 => "26.4",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|version| version.as_str() == value)
    }

    pub const fn meta(self) -> JavaVersionMeta {
        let (recipe_dir, tag_dir) = self.directories();
        JavaVersionMeta {
            id: self,
            pack_format: self.pack_format(),
            recipe_dir,
            tag_dir,
            has_vanilla_tags: !matches!(self, Self::V1p12 | Self::V1p13),
        }
    }

    const fn pack_format(self) -> Option<PackFormatVersion> {
        match self {
            Self::V1p12 => None,
            Self::V1p13 | Self::V1p14 => Some(PackFormatVersion::Single(4)),
            Self::V1p15 => Some(PackFormatVersion::Single(5)),
            Self::V1p16 => Some(PackFormatVersion::Single(6)),
            Self::V1p17 => Some(PackFormatVersion::Single(7)),
            Self::V1p18 => Some(PackFormatVersion::Single(9)),
            Self::V1p19 => Some(PackFormatVersion::Single(10)),
            Self::V1p20 => Some(PackFormatVersion::Single(15)),
            Self::V1p21 => Some(PackFormatVersion::Single(48)),
            Self::V1p21_2 => Some(PackFormatVersion::Single(57)),
            Self::V1p21_4 => Some(PackFormatVersion::Single(61)),
            Self::V1p21_5 => Some(PackFormatVersion::Single(71)),
            Self::V1p21_6 => Some(PackFormatVersion::Single(80)),
            Self::V1p21_7 => Some(PackFormatVersion::Single(81)),
            Self::V1p21_9 => Some(PackFormatVersion::MajorMinor {
                major: 88,
                minor: 0,
            }),
            Self::V1p21_11 => Some(PackFormatVersion::MajorMinor {
                major: 94,
                minor: 1,
            }),
            Self::V26p1 => Some(PackFormatVersion::MajorMinor {
                major: 101,
                minor: 1,
            }),
            Self::V26p2 => Some(PackFormatVersion::MajorMinor {
                major: 107,
                minor: 1,
            }),
            Self::V26p4 => Some(PackFormatVersion::MajorMinor {
                major: 129,
                minor: 0,
            }),
            Self::V26p3 => Some(PackFormatVersion::MajorMinor {
                major: 121,
                minor: 0,
            }),
        }
    }

    const fn directories(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Self::V1p12 => (None, None),
            Self::V1p13
            | Self::V1p14
            | Self::V1p15
            | Self::V1p16
            | Self::V1p17
            | Self::V1p18
            | Self::V1p19
            | Self::V1p20 => (Some("recipes"), Some("tags/items")),
            Self::V1p21
            | Self::V1p21_2
            | Self::V1p21_4
            | Self::V1p21_5
            | Self::V1p21_6
            | Self::V1p21_7
            | Self::V1p21_9
            | Self::V1p21_11
            | Self::V26p1
            | Self::V26p2
            | Self::V26p3
            | Self::V26p4 => (Some("recipe"), Some("tags/item")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub id: String,
    pub name: String,
    pub texture: Option<String>,
}

pub type VanillaTags = BTreeMap<String, Vec<String>>;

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

    pub fn iter_items(&self) -> impl ExactSizeIterator<Item = &ItemInfo> {
        self.items.iter()
    }

    pub fn vanilla_tags(&self) -> Arc<VanillaTags> {
        Arc::clone(&self.vanilla_tags)
    }

    pub fn item(&self, id: &str) -> Option<&ItemInfo> {
        let index = *self.items_by_id.get(id)?;
        self.items.get(index)
    }

    pub fn tag(&self, id: &str) -> Option<&[String]> {
        self.vanilla_tags.get(id).map(Vec::as_slice)
    }
}
