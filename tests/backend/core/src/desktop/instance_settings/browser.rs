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
fn schematic_import_and_browser_share_the_active_minecraft_directory() {
    for isolated in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
        let root = axlauncher_state::MinecraftRoot::new(temp.path().join(".minecraft"));
        let directory = root.path().join("versions/External");
        let settings = ManagedFile::MinecraftInstanceSettings.path(&directory);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            directory.join("External.json"),
            r#"{"id":"External","clientVersion":"1.20.1"}"#,
        )
        .unwrap();
        fs::write(
            settings,
            format!(r#"{{"schema_version":1,"isolated":{isolated}}}"#),
        )
        .unwrap();
        axlauncher_state::locations::update_locations(&data, |locations| {
            locations.save_minecraft_root(root.clone());
            Ok(())
        })
        .unwrap();
        let owner = discover_root(&data, &InstanceRoot::Minecraft(root.clone()))
            .instances
            .pop()
            .unwrap();
        let input = temp.path().join("arch.schem");
        fs::write(&input, b"arch").unwrap();
        owner
            .content_instance()
            .unwrap()
            .files(&data)
            .unwrap()
            .import_schematics(&[input])
            .unwrap();
        let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
        let active = if isolated {
            directory.as_path()
        } else {
            root.path()
        };
        let expected = active.join("schematics/arch.schem");
        let items = panel.entries().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path(), expected);
        assert_eq!(fs::read(expected).unwrap(), b"arch");
    }
}

#[test]
fn schematic_copy_rejects_duplicate_basenames_and_existing_targets() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let root = owner.location().working_directory().join("schematics");
    let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
    let output = tempfile::tempdir().unwrap();
    let data = data.into();
    let copy =
        || BrowserItem::apply_edit(&owner, &data, panel.entries().unwrap(), Some(output.path()));
    for folder in ["a", "b"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("tower.schem"), folder).unwrap();
    }
    assert!(copy().is_err());
    assert_eq!(fs::read_dir(output.path()).unwrap().count(), 0);
    fs::rename(root.join("b/tower.schem"), root.join("b/arch.schem")).unwrap();
    fs::write(output.path().join("ARCH.SCHEM"), b"keep").unwrap();
    assert!(copy().is_err());
    assert_eq!(fs::read(output.path().join("ARCH.SCHEM")).unwrap(), b"keep");
    assert!(!output.path().join("tower.schem").exists());
}

#[test]
fn schematic_import_checks_existing_case_variants_and_missing_sources() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let files = owner.content_instance().unwrap().files(&data).unwrap();
    let root = owner.location().working_directory().join("schematics");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Tower.SCHEM"), b"keep").unwrap();
    let first = temp.path().join("first.litematic");
    let conflict = temp.path().join("tower.schem");
    fs::write(&first, b"first").unwrap();
    fs::write(&conflict, b"second").unwrap();
    for source in [conflict, temp.path().join("missing.nbt")] {
        assert!(files.import_schematics(&[first.clone(), source]).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read(root.join("Tower.SCHEM")).unwrap(), b"keep");
    }
}

#[test]
fn schematic_reveal_falls_back_only_for_a_missing_directory() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
    let root = owner.location().working_directory();
    let folder = root.join("schematics");
    assert_eq!(panel.reveal_path().unwrap(), root);
    assert!(!folder.exists());
    fs::write(&folder, b"file").unwrap();
    assert!(panel.reveal_path().is_err());
    fs::remove_file(&folder).unwrap();
    fs::create_dir(&folder).unwrap();
    assert_eq!(panel.reveal_path().unwrap(), folder);
}

#[test]
fn disabled_schematics_keep_their_suffix_across_import_scan_and_copy() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
    let name = "keep.litematic.disabled";
    let input = temp.path().join(name);
    fs::write(&input, b"build").unwrap();
    owner
        .content_instance()
        .unwrap()
        .files(&data)
        .unwrap()
        .import_schematics(&[input])
        .unwrap();
    let items = panel.entries().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name(), name);
    let out = tempfile::tempdir().unwrap();
    BrowserItem::apply_edit(&owner, &data.into(), items, Some(out.path())).unwrap();
    assert_eq!(fs::read(out.path().join(name)).unwrap(), b"build");
    assert!(!out.path().join("keep.litematic").exists());
}

#[test]
#[cfg(any(unix, windows))]
fn schematic_paths_preserve_non_unicode_components() {
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;
    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt;
    #[cfg(unix)]
    let raw = OsString::from_vec(vec![0xff]);
    #[cfg(windows)]
    let raw = OsString::from_wide(&[0xd800]);
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let owner = instance(&data);
    let panel = FolderLocation::new(&owner, InstanceFolder::Schematics);
    let folder = owner
        .location()
        .working_directory()
        .join("schematics")
        .join(&raw);
    fs::create_dir_all(&folder).unwrap();
    let mut name = raw;
    name.push(".schem");
    fs::write(folder.join(&name), b"raw").unwrap();
    let items = panel.entries().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].path(), folder.join(&name));
    let out = tempfile::tempdir().unwrap();
    BrowserItem::apply_edit(&owner, &data.into(), items, Some(out.path())).unwrap();
    assert_eq!(fs::read(out.path().join(name)).unwrap(), b"raw");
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
