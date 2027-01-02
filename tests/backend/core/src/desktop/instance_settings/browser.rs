// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::{instance_discovery::discover_root, instance_model::InstanceRoot};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use std::{fs, io::Write};

fn instance(data: &DataDir) -> Instance {
    profile::create(data.path(DataPath::Profiles), "Test", Game::new("1.21.11")).unwrap();
    discover_root(data, &InstanceRoot::Workspace)
        .instances
        .pop()
        .unwrap()
}

#[test]
fn browser_copies_files_and_folders_without_overwriting_or_recycling_changed_files() {
    let temp = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let alias = temp.path().canonicalize().unwrap();
    #[cfg(not(windows))]
    let alias = temp
        .path()
        .join("..")
        .join(temp.path().file_name().unwrap());
    let data = DataDir::isolated(alias).unwrap();
    let owner = instance(&data);
    let data = data.into();
    let root = owner.location().working_directory();
    let folder = root.join("builds");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("tower.schematic"), b"tower").unwrap();
    let file = root.join("notes.txt");
    fs::write(&file, b"one").unwrap();
    let items = FolderLocation::new(&owner, InstanceFolder::Files)
        .entries()
        .unwrap();
    let named = |name: &str| items.iter().find(|i| i.name() == name).unwrap().clone();
    let destination = tempfile::tempdir().unwrap();
    let copy = |items| BrowserItem::apply_edit(&owner, &data, items, Some(destination.path()));
    copy(vec![named("notes.txt"), named("builds")]).unwrap();
    assert_eq!(
        fs::read(destination.path().join("builds/tower.schematic")).unwrap(),
        b"tower"
    );
    assert!(copy(vec![named("notes.txt")]).is_err());
    let protected = vec![named("notes.txt"), named(".axlprofile")];
    assert!(BrowserItem::apply_edit(&owner, &data, protected, None).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"one");
    assert!(BrowserItem::apply_edit(&owner, &data, vec![named("builds")], Some(&folder)).is_err());
    fs::write(&file, b"changed").unwrap();
    assert!(BrowserItem::apply_edit(&owner, &data, vec![named("notes.txt")], None).is_err());
    assert_eq!(fs::read(file).unwrap(), b"changed");
    assert_eq!(
        fs::read(destination.path().join("notes.txt")).unwrap(),
        b"one"
    );
}

#[test]
fn browser_edits_require_a_path_below_the_locked_instance() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let target = instance(&data).content_instance().unwrap();
    let files = target.files(&data).unwrap();
    let edit = BrowserEdit::CopyTo(temp.path());
    for path in [Path::new(""), Path::new("builds/../outside"), temp.path()] {
        assert_eq!(
            files.check_browser_edit(path, edit).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
}

#[test]
fn schematic_browser_finds_nested_files_and_copies_only_the_selection() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let root = owner.location().working_directory();
    let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
    assert!(panel.entries().unwrap().is_empty());
    let builds = root.join("schematics/builds");
    fs::create_dir_all(&builds).unwrap();
    fs::write(builds.join("tower.LITEMATIC"), b"tower").unwrap();
    fs::write(builds.join("notes.txt"), b"notes").unwrap();
    fs::write(root.join("outside.schem"), b"outside").unwrap();
    let items = panel.entries().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name(), "builds/tower.LITEMATIC");
    assert_eq!(items[0].path(), builds.join("tower.LITEMATIC"));
    let output = tempfile::tempdir().unwrap();
    BrowserItem::apply_edit(&owner, &data.into(), items, Some(output.path())).unwrap();
    assert_eq!(
        fs::read(output.path().join("tower.LITEMATIC")).unwrap(),
        b"tower"
    );
    assert!(!output.path().join("notes.txt").exists());
}

#[test]
fn schematic_import_rejects_conflicts_before_copying_any_file() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let folder = owner.location().working_directory().join("schematics");
    let files = owner.content_instance().unwrap().files(&data).unwrap();
    let sources = [
        "tower.litematic",
        "arch.schem",
        "path.schematic",
        "tree.nbt",
    ]
    .map(|name| temp.path().join(name));
    for source in &sources {
        fs::write(source, b"original").unwrap();
    }
    files.import_schematics(&sources).unwrap();
    for source in &sources {
        assert_eq!(
            fs::read(folder.join(source.file_name().unwrap())).unwrap(),
            b"original"
        );
    }
    fs::write(&sources[0], b"changed").unwrap();
    let new = temp.path().join("new.schem");
    fs::write(&new, b"new").unwrap();
    let invalid = temp.path().join("test.exe");
    fs::write(&invalid, b"invalid").unwrap();
    for conflict in [sources[0].clone(), new.clone(), invalid] {
        assert!(files.import_schematics(&[new.clone(), conflict]).is_err());
        assert!(!folder.join("new.schem").exists());
    }
    assert_eq!(
        fs::read(folder.join("tower.litematic")).unwrap(),
        b"original"
    );
    assert!(!folder.join("test.exe").exists());
}

#[test]
fn sections_only_include_their_own_files_and_worlds_require_a_marker() {
    let temp = tempfile::tempdir().unwrap();
    let instance = instance(&DataDir::isolated(temp.path()).unwrap());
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
    let instance = instance(&DataDir::isolated(temp.path()).unwrap());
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
