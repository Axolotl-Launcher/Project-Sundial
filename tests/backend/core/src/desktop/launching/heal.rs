// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use super::*;

#[test]
fn an_unreadable_content_cache_does_not_block_a_launch() {
    let root = tempfile::tempdir().unwrap();
    let instance = root.path();
    fs::write(
        ManagedFile::InstanceContentCache.path(instance),
        b"not a cache",
    )
    .unwrap();
    let linker = ResourceLinker::new(
        axlauncher_storage::ShareLinkPolicy::deny_all(),
        axlauncher_storage::RunMode::Installed,
    );

    assert!(heal_instance_content(instance, &linker).is_ok());
}
