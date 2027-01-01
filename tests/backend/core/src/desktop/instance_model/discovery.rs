// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_storage::{DirectoryDocument, VersionPath};
use std::fs;

#[test]
fn workspace_discovery_reuses_candidates_but_reads_the_current_manifests() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    let root = InstanceRoot::Workspace;
    let first = profile::create(profiles, "First", profile::Game::new("1.21")).unwrap();
    let second = profile::create(profiles, "Second", profile::Game::new("1.21")).unwrap();
    let snapshot = read_snapshot(&data, &root);
    fs::copy(
        DirectoryDocument::Profile.path(&first),
        DirectoryDocument::Profile.path(&second),
    )
    .unwrap();
    profile::create(profiles, "Later", profile::Game::new("1.21")).unwrap();

    let scan = discover_with_directories(&data, &root, snapshot);
    assert_eq!(scan.instances.len(), 2);
    assert_eq!(scan.instances[0].id(), scan.instances[1].id());
    assert!(
        scan.issues
            .iter()
            .any(|issue| issue.contains("profile ID also used"))
    );
    let next = discover_changed_root(&data, &root, scan.directory_snapshot()).unwrap();
    assert_eq!(next.instances.len(), 3);
    let fallback = discover_with_directories(&data, &root, InstanceDirectorySnapshot::default());
    assert_eq!(fallback.instances.len(), 3);
    assert!(
        !fallback
            .directory_snapshot()
            .matches(next.directory_snapshot())
    );
}

#[test]
fn minecraft_discovery_rechecks_version_folders_without_adding_late_entries() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("data")).unwrap();
    let native = MinecraftRoot::new(temp.path().join("game"));
    let tree = minecraft_tree(&data, &native);
    let root = InstanceRoot::Minecraft(native);
    let add = |id: &str| {
        let path = tree.version_path(id, VersionPath::Document);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!(r#"{{"id":"{id}"}}"#)).unwrap();
    };
    add("before");
    add("steady");
    let snapshot = read_snapshot(&data, &root);
    let before = tree.versions().join("before");
    fs::rename(&before, temp.path().join("moved")).unwrap();
    fs::write(before, "now a regular file").unwrap();
    add("later");

    let scan = discover_with_directories(&data, &root, snapshot);
    assert_eq!(scan.instances.len(), 1);
    assert_eq!(scan.instances[0].name(), "steady");
    let next = discover_changed_root(&data, &root, scan.directory_snapshot()).unwrap();
    assert_eq!(next.instances.len(), 2);
    assert_eq!(next.instances[0].name(), "later");
}
