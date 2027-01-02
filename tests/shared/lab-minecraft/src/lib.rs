// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn embedded_archive_matches_the_manifest_digest() {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;

    let digest: [u8; 32] = Sha256::digest(archive_bytes()).into();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        write!(hex, "{byte:02x}").expect("write to string");
    }
    assert_eq!(hex, archive_digest_hex().expect("embedded manifest"));
    let files = manifest().expect("embedded manifest");
    let mut expected = vec![
        "texture-atlas.webp".to_owned(),
        "texture-atlas.json".to_owned(),
        "vanilla/item-name-index.json".to_owned(),
        "vanilla/potions.json".to_owned(),
        "vanilla/potion-items.json".to_owned(),
    ];
    for version in JAVA_VERSIONS.iter() {
        let id = version.id.as_str();
        expected.push(format!("items/{id}.json"));
        if version.has_vanilla_tags {
            expected.push(format!("tags/{id}.json"));
        }
    }
    expected.sort();
    let actual: Vec<_> = files.iter().map(|file| &file.path).collect();
    assert_eq!(actual, expected.iter().collect::<Vec<_>>());
}
