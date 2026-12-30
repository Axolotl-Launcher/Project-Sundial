// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition version metadata and ordering.

use std::cmp::Ordering;
use std::sync::LazyLock;

use crate::types::{JavaVersionId, JavaVersionMeta};

/// The version whose item manifest and atlas back icon lookups.
pub const LATEST_JAVA_VERSION: JavaVersionId = JavaVersionId::V26p3;

/// Every bundled version, newest first.
pub static JAVA_VERSIONS: LazyLock<[JavaVersionMeta; 20]> =
    LazyLock::new(|| JavaVersionId::ALL.map(JavaVersionId::meta));

/// Datapack metadata for a version identifier.
pub fn get_java_version_meta(version: JavaVersionId) -> JavaVersionMeta {
    version.meta()
}

/// Compares dotted release numbers, treating missing components as zero.
pub fn compare_minecraft_versions(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        let (left_part, right_part) = (left.next(), right.next());
        if left_part.is_none() && right_part.is_none() {
            return Ordering::Equal;
        }
        let left = left_part
            .and_then(|part| part.parse::<i64>().ok())
            .unwrap_or(0);
        let right = right_part
            .and_then(|part| part.parse::<i64>().ok())
            .unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
    }
}

/// Whether a bundled version is at least `minimum`.
pub fn is_version_at_least(version: JavaVersionId, minimum: &str) -> bool {
    compare_minecraft_versions(version.as_str(), minimum) != Ordering::Less
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/versions.rs"]
mod tests;
