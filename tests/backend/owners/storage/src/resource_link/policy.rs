// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use super::*;

#[test]
fn no_portable_roots_limits_managed_links_to_global_share() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let policy = ShareLinkPolicy::for_data(&data, Vec::new());

    assert!(policy.portable_roots().is_empty());
    assert!(policy.allows(data.game().root()));
    assert!(!policy.allows(root.path()));
}

#[test]
fn an_owner_resolved_portable_root_extends_the_managed_roots() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let portable = root.path().join("pack");
    fs::create_dir_all(&portable).unwrap();

    let policy = ShareLinkPolicy::for_data(&data, [portable.clone()]);

    assert_eq!(policy.portable_roots().len(), 1);
    assert!(policy.allows(&portable.join(".axolotl/share/mods/mod.jar")));
    assert!(!policy.allows(&root.path().join("gone/mod.jar")));
}

#[test]
fn portable_mode_includes_the_active_package_root() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let portable = root.path().join("portable");
    fs::create_dir_all(portable.join(".axolotl")).unwrap();
    let data = crate::DataDir::from_resolved_roots(
        crate::Layers::new(
            root.path().to_path_buf(),
            data.layers().device_user().to_path_buf(),
            portable.clone(),
            None,
        ),
        crate::RunMode::Portable,
    )
    .unwrap();
    let policy = ShareLinkPolicy::for_data(&data, Vec::new());

    assert!(policy.allows(&portable.join(".axolotl/share/mods/mod.jar")));
}

#[test]
fn portable_mode_still_accepts_the_l0_share_root() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let portable = root.path().join("portable");
    fs::create_dir_all(portable.join(".axolotl")).unwrap();
    let data = crate::DataDir::from_resolved_roots(
        crate::Layers::new(
            root.path().to_path_buf(),
            data.layers().device_user().to_path_buf(),
            portable.clone(),
            None,
        ),
        crate::RunMode::Portable,
    )
    .unwrap();
    let policy = ShareLinkPolicy::for_data(&data, Vec::new());
    let l0_share = root.path().join(".axolotl/share");
    fs::create_dir_all(&l0_share).unwrap();
    fs::write(l0_share.join("mod.jar"), b"l0").unwrap();

    assert!(policy.allows(&l0_share.join("mod.jar")));
    assert_ne!(policy.global_share(), Some(portable.as_path()));
}
