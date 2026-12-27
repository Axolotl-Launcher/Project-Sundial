// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition version metadata and ordering.

use std::cmp::Ordering;
use std::sync::LazyLock;

use crate::types::{JavaVersionId, JavaVersionMeta, PackFormatVersion};

/// The version whose item manifest and atlas back icon lookups.
pub const LATEST_JAVA_VERSION: JavaVersionId = JavaVersionId::V26_3;

/// Every bundled version, newest first.
pub static JAVA_VERSIONS: LazyLock<[JavaVersionMeta; 20]> =
    LazyLock::new(|| JavaVersionId::ALL.map(JavaVersionId::meta));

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

/// Datapack metadata for a version identifier.
pub fn get_java_version_meta(version: JavaVersionId) -> JavaVersionMeta {
    version.meta()
}

/// Compares dotted release numbers, treating missing components as zero.
pub fn compare_minecraft_versions(a: &str, b: &str) -> Ordering {
    let left: Vec<i64> = a.split('.').map(|part| part.parse().unwrap_or(0)).collect();
    let right: Vec<i64> = b.split('.').map(|part| part.parse().unwrap_or(0)).collect();
    for index in 0..left.len().max(right.len()) {
        let difference =
            left.get(index).copied().unwrap_or(0) - right.get(index).copied().unwrap_or(0);
        if difference != 0 {
            return difference.cmp(&0);
        }
    }
    Ordering::Equal
}

/// Whether a bundled version is at least `minimum`.
pub fn is_version_at_least(version: JavaVersionId, minimum: &str) -> bool {
    compare_minecraft_versions(version.as_str(), minimum) != Ordering::Less
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/versions.rs"]
mod tests;
