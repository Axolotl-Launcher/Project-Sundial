// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::types::{JavaVersionId, PackFormatVersion};
use std::cmp::Ordering;

#[test]
fn versions_cover_expected_pack_formats() {
    assert_eq!(JavaVersionId::ALL.len(), 21);
    assert_eq!(LATEST_JAVA_VERSION, JavaVersionId::V26p4);
    let legacy = get_java_version_meta(JavaVersionId::V1p12);
    assert_eq!(legacy.pack_format, None);
    assert!(!legacy.has_vanilla_tags);
    let one_sixteen = get_java_version_meta(JavaVersionId::V1p16);
    assert_eq!(one_sixteen.pack_format, Some(PackFormatVersion::Single(6)));
    let one_nineteen = get_java_version_meta(JavaVersionId::V1p19);
    assert_eq!(
        one_nineteen.pack_format,
        Some(PackFormatVersion::Single(10))
    );
    let one_twenty = get_java_version_meta(JavaVersionId::V1p20);
    assert_eq!(one_twenty.pack_format, Some(PackFormatVersion::Single(15)));
    assert_eq!(one_twenty.recipe_dir, Some("recipes"));
    assert_eq!(one_twenty.tag_dir, Some("tags/items"));
    let one_twenty_one = get_java_version_meta(JavaVersionId::V1p21);
    assert_eq!(
        one_twenty_one.pack_format,
        Some(PackFormatVersion::Single(48))
    );
    assert_eq!(one_twenty_one.recipe_dir, Some("recipe"));
    assert_eq!(one_twenty_one.tag_dir, Some("tags/item"));
    let split = get_java_version_meta(JavaVersionId::V1p21_9);
    assert_eq!(
        split.pack_format,
        Some(PackFormatVersion::MajorMinor {
            major: 88,
            minor: 0
        })
    );
    let previous = get_java_version_meta(JavaVersionId::V26p3);
    assert_eq!(
        previous.pack_format,
        Some(PackFormatVersion::MajorMinor {
            major: 121,
            minor: 0
        })
    );
    let latest = get_java_version_meta(JavaVersionId::V26p4);
    assert_eq!(JavaVersionId::ALL.first(), Some(&LATEST_JAVA_VERSION));
    assert_eq!(JavaVersionId::parse("26.4"), Some(latest.id));
    assert_eq!(
        latest.pack_format,
        Some(PackFormatVersion::MajorMinor {
            major: 129,
            minor: 0
        })
    );
    assert_eq!(latest.recipe_dir, Some("recipe"));
    assert_eq!(latest.tag_dir, Some("tags/item"));
    assert!(latest.has_vanilla_tags);
}

#[test]
fn versions_parse_and_compare() {
    assert_eq!(
        JavaVersionId::parse("1.21.11"),
        Some(JavaVersionId::V1p21_11)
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
    assert!(is_version_at_least(JavaVersionId::V1p21, "1.20.5"));
    assert!(!is_version_at_least(JavaVersionId::V1p12, "1.13"));
    assert_eq!(
        compare_minecraft_versions("9223372036854775807", "-9223372036854775808"),
        Ordering::Greater
    );
    assert_eq!(
        compare_minecraft_versions("-9223372036854775808", "9223372036854775807"),
        Ordering::Less
    );
    assert_eq!(compare_minecraft_versions("1.0", "1"), Ordering::Equal);
}
