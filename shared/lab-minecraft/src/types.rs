// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Version identifiers and value types shared by every Lab data consumer.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A Java Edition version identifier with bundled item data; `p` separates point releases.
///
/// Each id names a release line whose manifests and data pack format match the
/// latest release in that line: `V1p16` uses format 6 (1.16.2–1.16.5), `V1p19`
/// uses format 12 (1.19.4), and `V1p20` uses format 15 (1.20–1.20.1).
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
}

/// A data pack format declared in `pack.mcmeta`.
///
/// Before 1.21.9 `pack_format` is a single number. From 1.21.9 the data pack
/// version is a `major.minor` pair written to `min_format` and `max_format`
/// as `[major, minor]`; resource packs use a separate version number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormatVersion {
    Single(u32),
    MajorMinor { major: u32, minor: u32 },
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

    /// The identifier as it appears in asset file names and user interfaces.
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
            has_vanilla_tags: !matches!(self, Self::V1p12 | Self::V1p13),
        }
    }

    const fn pack_format(self) -> Option<PackFormatVersion> {
        match self {
            Self::V1p12 => None,
            Self::V1p13 | Self::V1p14 => Some(PackFormatVersion::Single(4)), // 1.13–1.14.4
            Self::V1p15 => Some(PackFormatVersion::Single(5)),               // 1.15–1.16.1
            Self::V1p16 => Some(PackFormatVersion::Single(6)),               // 1.16.2–1.16.5
            Self::V1p17 => Some(PackFormatVersion::Single(7)),               // 1.17–1.17.1
            Self::V1p18 => Some(PackFormatVersion::Single(9)),               // 1.18.2
            Self::V1p19 => Some(PackFormatVersion::Single(12)),              // 1.19.4
            Self::V1p20 => Some(PackFormatVersion::Single(15)),              // 1.20–1.20.1
            Self::V1p21 => Some(PackFormatVersion::Single(48)),              // 1.21–1.21.1
            Self::V1p21_2 => Some(PackFormatVersion::Single(57)),            // 1.21.2–1.21.3
            Self::V1p21_4 => Some(PackFormatVersion::Single(61)),            // 1.21.4
            Self::V1p21_5 => Some(PackFormatVersion::Single(71)),            // 1.21.5
            Self::V1p21_6 => Some(PackFormatVersion::Single(80)),            // 1.21.6
            Self::V1p21_7 => Some(PackFormatVersion::Single(81)),            // 1.21.7–1.21.8
            Self::V1p21_9 => Some(PackFormatVersion::MajorMinor {
                major: 88,
                minor: 0,
            }), // 1.21.9–1.21.10
            Self::V1p21_11 => Some(PackFormatVersion::MajorMinor {
                major: 94,
                minor: 1,
            }), // 1.21.11
            Self::V26p1 => Some(PackFormatVersion::MajorMinor {
                major: 101,
                minor: 1,
            }), // 26.1–26.1.2
            Self::V26p2 => Some(PackFormatVersion::MajorMinor {
                major: 107,
                minor: 1,
            }), // 26.2
            Self::V26p3 => Some(PackFormatVersion::MajorMinor {
                major: 121,
                minor: 0,
            }), // 26.3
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
            | Self::V26p3 => (Some("recipe"), Some("tags/item")),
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
