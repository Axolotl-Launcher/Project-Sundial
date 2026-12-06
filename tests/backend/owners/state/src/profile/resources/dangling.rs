// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use axlauncher_storage::ShareLinkPolicy;

use super::{create_link, scan_resources_with_policy};
use crate::test_support::TempRoot;

#[cfg(any(unix, windows))]
#[test]
fn a_dangling_managed_link_is_ignored_by_the_scan() {
    let temp = TempRoot::new();
    let share = temp.path().join("share");
    fs::create_dir_all(&share).unwrap();
    let policy = ShareLinkPolicy::new(Some(share.clone()), []);
    fs::create_dir_all(temp.path().join("mods")).unwrap();
    create_link(
        &share.join("vanished.jar"),
        &temp.path().join("mods/managed.jar"),
    );

    let resources = scan_resources_with_policy(temp.path(), &policy).unwrap();

    assert!(resources.is_empty());
}
