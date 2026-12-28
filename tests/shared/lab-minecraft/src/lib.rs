// SPDX-FileCopyrightText: 2026 Axolotl Team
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
    assert_eq!(hex, archive_digest_hex());
    assert_eq!(manifest().len(), 43);
    assert!(
        manifest()
            .iter()
            .any(|file| file.path == "texture-atlas.webp")
    );
}
