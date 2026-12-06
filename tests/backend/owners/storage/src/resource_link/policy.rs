// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use super::*;

#[test]
fn a_missing_registry_limits_managed_links_to_global_share() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let policy = ShareLinkPolicy::from_data_dir(&data).unwrap();

    assert!(policy.portable_roots().is_empty());
    assert!(policy.allows(data.game().root()));
    assert!(!policy.allows(root.path()));
}

#[test]
fn a_live_portable_registration_extends_the_managed_roots() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let portable = root.path().join("pack");
    fs::create_dir_all(&portable).unwrap();
    let registry = data
        .layers()
        .device_user()
        .join(".axolotl")
        .join("archives.json");
    fs::create_dir_all(registry.parent().unwrap()).unwrap();
    fs::write(
        &registry,
        serde_json::json!({
            "schema_version": 1,
            "archives": [
                { "archive_id": "aaaaaaaaaaaaaaaaaaaaaaaaaa", "root_path": portable.to_string_lossy(), "executable_path": portable.join("axlauncher").to_string_lossy(), "mode": "portable" },
                { "archive_id": "bbbbbbbbbbbbbbbbbbbbbbbbbb", "root_path": root.path().join("gone").to_string_lossy(), "executable_path": root.path().join("gone/axlauncher").to_string_lossy(), "mode": "portable" }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let policy = ShareLinkPolicy::from_data_dir(&data).unwrap();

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
    let policy = ShareLinkPolicy::from_data_dir(&data).unwrap();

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
    let policy = ShareLinkPolicy::from_data_dir(&data).unwrap();
    let l0_share = root.path().join(".axolotl/share");
    fs::create_dir_all(&l0_share).unwrap();
    fs::write(l0_share.join("mod.jar"), b"l0").unwrap();

    assert!(policy.allows(&l0_share.join("mod.jar")));
    assert_ne!(policy.global_share(), Some(portable.as_path()));
}
