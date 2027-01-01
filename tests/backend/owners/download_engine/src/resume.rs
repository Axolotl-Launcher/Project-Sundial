// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Checkpoint, identity};

#[test]
fn persistent_staging_requires_a_large_sha1_verified_file() {
    assert!(
        identity(8 * 1024 * 1024 - 1, &"a".repeat(40))
            .unwrap()
            .is_none()
    );
    assert!(
        identity(8 * 1024 * 1024, &"a".repeat(40))
            .unwrap()
            .is_some()
    );
    assert!(identity(8 * 1024 * 1024, "bad").unwrap().is_none());
}

#[test]
fn checkpoint_waits_for_four_mib_or_two_seconds() {
    let mut checkpoint = Checkpoint {
        last_bytes: 0,
        last_at: std::time::Instant::now(),
    };
    assert!(!checkpoint.due(4 * 1024 * 1024 - 1));
    assert!(checkpoint.due(4 * 1024 * 1024));
    checkpoint.last_at -= std::time::Duration::from_secs(2);
    assert!(checkpoint.due(4 * 1024 * 1024 + 1));
}
