// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cmp::Ordering;
use std::sync::LazyLock;

use crate::types::{JavaVersionId, JavaVersionMeta};

pub const LATEST_JAVA_VERSION: JavaVersionId = JavaVersionId::V26p4;

pub static JAVA_VERSIONS: LazyLock<[JavaVersionMeta; JavaVersionId::ALL.len()]> =
    LazyLock::new(|| JavaVersionId::ALL.map(JavaVersionId::meta));

pub fn get_java_version_meta(version: JavaVersionId) -> JavaVersionMeta {
    version.meta()
}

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

pub fn is_version_at_least(version: JavaVersionId, minimum: &str) -> bool {
    compare_minecraft_versions(version.as_str(), minimum) != Ordering::Less
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/versions.rs"]
mod tests;
