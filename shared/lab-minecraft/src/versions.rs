// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition version metadata and ordering.

use std::cmp::Ordering;
use std::sync::LazyLock;

use crate::types::{JavaVersionId, JavaVersionMeta};

/// The version whose item manifest and atlas back icon lookups.
pub const LATEST_JAVA_VERSION: JavaVersionId = JavaVersionId::V26_3;

/// Every bundled version, newest first.
pub static JAVA_VERSIONS: LazyLock<[JavaVersionMeta; 20]> =
    LazyLock::new(|| JavaVersionId::ALL.map(JavaVersionId::meta));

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
