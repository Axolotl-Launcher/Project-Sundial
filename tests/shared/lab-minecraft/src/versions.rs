// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::types::{JavaVersionId, PackFormatVersion};
use std::cmp::Ordering;

#[test]
fn versions_cover_expected_pack_formats() {
    assert_eq!(JavaVersionId::ALL.len(), 20);
    assert_eq!(LATEST_JAVA_VERSION, JavaVersionId::V26_3);
    let legacy = get_java_version_meta(JavaVersionId::V1_12);
    assert_eq!(legacy.pack_format, None);
    assert!(!legacy.has_vanilla_tags);
    let one_twenty = get_java_version_meta(JavaVersionId::V1_20);
    assert_eq!(one_twenty.pack_format, Some(PackFormatVersion::Single(15)));
    assert_eq!(one_twenty.recipe_dir, Some("recipes"));
    assert_eq!(one_twenty.tag_dir, Some("tags/items"));
    let one_twenty_one = get_java_version_meta(JavaVersionId::V1_21);
    assert_eq!(
        one_twenty_one.pack_format,
        Some(PackFormatVersion::Single(48))
    );
    assert_eq!(one_twenty_one.recipe_dir, Some("recipe"));
    assert_eq!(one_twenty_one.tag_dir, Some("tags/item"));
    let latest = get_java_version_meta(JavaVersionId::V26_3);
    assert_eq!(latest.pack_format, Some(PackFormatVersion::Split(121, 0)));
    assert!(latest.has_vanilla_tags);
}

#[test]
fn versions_parse_and_compare() {
    assert_eq!(
        JavaVersionId::parse("1.21.11"),
        Some(JavaVersionId::V1_21_11)
    );
    assert_eq!(JavaVersionId::parse("1.21.3"), None);
    assert_eq!(compare_minecraft_versions("1.20", "1.20.1"), Ordering::Less);
    assert_eq!(
        compare_minecraft_versions("1.21.2", "1.21.2"),
        Ordering::Equal
    );
    assert_eq!(
        compare_minecraft_versions("26.3", "1.21.11"),
        Ordering::Greater
    );
    assert!(is_version_at_least(JavaVersionId::V1_21, "1.20.5"));
    assert!(!is_version_at_least(JavaVersionId::V1_12, "1.13"));
}
