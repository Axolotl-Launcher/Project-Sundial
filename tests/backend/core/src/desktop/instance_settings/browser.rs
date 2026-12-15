// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::{instance_discovery::discover_root, instance_model::InstanceRoot};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use std::{fs, io::Write};

fn instance(temp: &tempfile::TempDir) -> Instance {
    let data = DataDir::isolated(temp.path()).unwrap();
    profile::create(data.path(DataPath::Profiles), "Test", Game::new("1.21.11")).unwrap();
    discover_root(&data, &InstanceRoot::Workspace)
        .instances
        .pop()
        .unwrap()
}

#[test]
fn sections_only_include_their_own_files_and_worlds_require_a_marker() {
    let temp = tempfile::tempdir().unwrap();
    let instance = instance(&temp);
    let root = instance.location().working_directory();
    let worlds = FolderLocation::new(&instance, InstanceFolder::Worlds);
    assert!(worlds.entries().unwrap().is_empty());
    fs::create_dir_all(root.join("saves/First")).unwrap();
    fs::create_dir_all(root.join("saves/Incomplete")).unwrap();
    fs::write(root.join("saves/First/level.dat"), b"level").unwrap();
    fs::write(root.join("saves/First/icon.png"), b"icon").unwrap();
    let rows = worlds.entries().unwrap();
    assert_eq!(rows.len(), 1);
    let first = rows.first().unwrap();
    assert_eq!(first.name(), "First");
    assert!(first.artwork().unwrap().ends_with("icon.png"));
    let files = first.enter().unwrap();
    assert_eq!(files.entries().unwrap().len(), 2);
    let parent = files.parent().unwrap();
    assert_eq!(parent.section(), InstanceFolder::Worlds);
    assert!(parent.parent().is_none());
    let shots = FolderLocation::new(&instance, InstanceFolder::Screenshots);
    fs::create_dir(root.join("screenshots")).unwrap();
    fs::write(root.join("screenshots/frame.PNG"), b"image").unwrap();
    fs::write(root.join("screenshots/notes.txt"), b"notes").unwrap();
    let items = shots.entries().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items.first().unwrap().name(), "frame.PNG");
    assert!(items.first().unwrap().read_log().is_err());
}

#[test]
fn recent_log_text_is_bounded_for_plain_and_archived_logs() {
    let temp = tempfile::tempdir().unwrap();
    let instance = instance(&temp);
    let logs = instance.location().working_directory().join("logs");
    fs::create_dir_all(&logs).unwrap();
    let text = format!("{}\n[INFO] Done", "a".repeat(PREVIEW_BYTES));
    fs::write(logs.join("latest.log"), &text).unwrap();
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(text.as_bytes()).unwrap();
    fs::write(logs.join("old.log.gz"), zip.finish().unwrap()).unwrap();
    fs::write(logs.join("skip.dat"), b"other").unwrap();
    let rows = FolderLocation::new(&instance, InstanceFolder::Logs)
        .entries()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.first().unwrap().name(), "latest.log");
    for log in rows {
        let preview = log.read_log().unwrap();
        assert_eq!(preview.len(), PREVIEW_BYTES);
        assert!(preview.ends_with("[INFO] Done"));
    }
}
