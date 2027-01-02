// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use futures::executor::block_on;
use std::sync::Arc;

#[test]
fn unlinking_a_native_pack_allows_shared_isolation_without_touching_content() {
    use crate::desktop::instance_discovery::discover_root;
    use crate::desktop::instance_model::InstanceRoot;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    write_version(&game, "Pack", r#"{"id":"Pack"}"#);
    let directory = game.versions().join("Pack");
    let settings = axlauncher_storage::ManagedFile::MinecraftInstanceSettings.path(&directory);
    let lock = axlauncher_storage::ManagedFile::MinecraftPackLock.path(&directory);
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, r#"{"schema_version":1,"pack":{"project":"modrinth:pack","version":"modrinth:version","version_label":"1","file_name":"pack.mrpack","archive_sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","options":[]}}"#).unwrap();
    std::fs::write(&lock, r#"{"files":{}}"#).unwrap();
    let content = directory.join("options.txt");
    std::fs::write(&content, b"keep").unwrap();
    let registered = InstanceRoot::Minecraft(root);
    let entry = discover_root(&data, &registered).instances.remove(0);
    let target = Arc::new(InstanceTarget::from_instance(&entry, &data).unwrap());
    let events = lifecycle.events();
    let (sender, updates) = mpsc::channel();
    let _observation = events
        .register(
            registered.scope(&data.clone().into(), &events),
            Registration::post_hook(
                CallbackOptions::new("minecraft-unlink-test", 0, DEADLINE),
                Commits(sender),
            ),
        )
        .unwrap();
    assert!(matches!(
        block_on(submit_isolation(
            target.clone(),
            data.clone().into(),
            events.clone(),
            false
        )),
        Err(crate::desktop::instances::InstanceCommandError::Linked)
    ));
    block_on(submit_unlink_pack(
        target.clone(),
        data.clone().into(),
        events.clone(),
    ))
    .unwrap();
    let (_, commit) = updates.recv_timeout(DEADLINE).unwrap();
    assert_eq!(commit.change(), InstanceChange::PackUnlinked);
    assert!(
        discover_root(&data, &registered).instances[0]
            .pack_link()
            .is_none()
    );
    assert!(!lock.exists());
    assert_eq!(std::fs::read(content).unwrap(), b"keep");
    block_on(submit_isolation(target, data.into(), events, false)).unwrap();
}

#[test]
fn minecraft_rename_observes_the_destination_key_and_moves_the_java_choice() {
    use crate::desktop::instance_discovery::discover_root;
    use crate::desktop::instance_model::InstanceRoot;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    write_version(&game, "Original", r#"{"id":"Original"}"#);
    let saved_root = &data;
    let java_path = temp.path().join("java");
    state::javas::update(saved_root, |saved| {
        saved.set_minecraft_preference(root.id(), "Original", Some(java_path.clone()))
    })
    .unwrap();
    let registered = InstanceRoot::Minecraft(root.clone());
    let entry = discover_root(&data, &registered).instances.remove(0);
    let target = InstanceTarget::from_instance(&entry, &data).unwrap();
    let events = lifecycle.events();
    let (sender, updates) = mpsc::channel();
    let _observation = events
        .register(
            registered.scope(&data.clone().into(), &events),
            Registration::post_hook(
                CallbackOptions::new("minecraft-rename-test", 0, DEADLINE),
                Commits(sender),
            ),
        )
        .unwrap();
    target.check_scope(&data).unwrap();
    let renamed = target
        .native
        .as_ref()
        .unwrap()
        .rename(&data, &events, "New name", &EditCancellation::default())
        .unwrap();
    let (_, commit) = updates.recv_timeout(DEADLINE).unwrap();
    let entry = discover_root(&data, &registered).instances.remove(0);
    assert_eq!(renamed, entry.location().directory());
    assert_eq!(commit.instance(), Some(entry.id()));
    let java = state::javas::load(saved_root).unwrap();
    assert_eq!(java.minecraft_preference(root.id(), "Original"), None);
    assert_eq!(
        java.minecraft_preference(root.id(), "New name"),
        Some(java_path.as_path())
    );
}

#[test]
fn minecraft_deletion_clears_only_the_removed_folders_java_choice() {
    use crate::desktop::instance_discovery::discover_root;
    use crate::desktop::instance_model::InstanceRoot;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    for (name, json) in [
        ("base", r#"{"id":"base"}"#),
        ("dependent", r#"{"id":"dependent","inheritsFrom":"base"}"#),
    ] {
        write_version(&game, name, json);
    }
    let java_path = temp.path().join("java");
    let data_root = &data;
    state::javas::update(data_root, |saved| {
        for folder in ["base", "dependent"] {
            saved.set_minecraft_preference(root.id(), folder, Some(java_path.clone()));
        }
    })
    .unwrap();
    let entry = discover_root(&data, &InstanceRoot::Minecraft(root.clone()))
        .instances
        .remove(0);
    let target = InstanceTarget::from_instance(&entry, &data).unwrap();
    let events = lifecycle.events();
    assert!(
        target
            .delete(&data, &events)
            .unwrap_err()
            .contains("references")
    );
    assert_eq!(
        state::javas::load(data_root)
            .unwrap()
            .minecraft_preference(root.id(), "base"),
        Some(java_path.as_path())
    );

    write_version(&game, "dependent", r#"{"id":"dependent"}"#);
    target.delete(&data, &events).unwrap();
    assert!(!entry.location().directory().exists());
    let saved = state::javas::load(data_root).unwrap();
    assert_eq!(saved.minecraft_preference(root.id(), "base"), None);
    assert_eq!(
        saved.minecraft_preference(root.id(), "dependent"),
        Some(java_path.as_path())
    );
}

#[test]
fn minecraft_java_writes_refuse_a_folder_edit_and_a_deleted_instance() {
    use crate::desktop::instance_discovery::discover_root;
    use crate::desktop::instance_model::InstanceRoot;
    use axlauncher_storage::GameAccess;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    write_version(&game, "Original", r#"{"id":"Original"}"#);
    let entry = discover_root(&data, &InstanceRoot::Minecraft(root))
        .instances
        .remove(0);
    let runtime = java::test_runtime(&temp.path().join("test-java"), 21);
    let runtime = java::add(&data, &runtime).unwrap();
    let select = || java::set_minecraft_preference(&data, &events, &entry, Some(runtime.path()));

    let edits = game.lock(GameAccess::EditVersion("Original")).unwrap();
    assert!(matches!(
        select(),
        Err(java::JavaCatalogError::InstanceLock(_))
    ));
    assert_eq!(java::list(&data).unwrap().instance_preference(&entry), None);
    drop(edits);
    select().unwrap();
    assert_eq!(
        java::list(&data).unwrap().instance_preference(&entry),
        Some(runtime.path())
    );

    InstanceTarget::from_instance(&entry, &data)
        .unwrap()
        .delete(&data, &events)
        .unwrap();
    assert!(matches!(
        select(),
        Err(java::JavaCatalogError::InstanceChanged)
    ));
    assert_eq!(java::list(&data).unwrap().instance_preference(&entry), None);
}

fn register_minecraft(
    data: &DataDir,
    parent: &Path,
    lifecycle: &DesktopLifecycle,
) -> (axlauncher_state::MinecraftRoot, axlauncher_storage::GameDir) {
    use crate::desktop::{bootstrap::load_startup_with_events, settings::SettingsRequest};
    use axlauncher_storage::{GameDir, GameLayout};

    let directory = parent.join("minecraft");
    std::fs::create_dir(&directory).unwrap();
    let (_, client) = load_startup_with_events(data.clone(), &lifecycle.events());
    let committed = futures::executor::block_on(
        client
            .unwrap()
            .submit(SettingsRequest::AddMinecraftRoot(directory)),
    )
    .unwrap()
    .unwrap();
    let settings = committed.payload().snapshot();
    let root = settings.minecraft_roots().next().unwrap().clone();
    let tree = GameDir::new(
        root.path(),
        GameLayout::Minecraft {
            launcher_cache: data.path(DataPath::Cache).to_owned(),
        },
    );
    (root, tree)
}

fn write_version(game: &axlauncher_storage::GameDir, name: &str, json: &str) {
    let document = game.version_path(name, axlauncher_storage::VersionPath::Document);
    std::fs::create_dir_all(document.parent().unwrap()).unwrap();
    std::fs::write(document, json).unwrap();
}

#[test]
fn isolated_browser_protects_launch_files_and_native_contents_only_at_the_root() {
    use crate::desktop::{instance_discovery::discover_root, instance_model::InstanceRoot};
    use axlauncher_state::profile::BrowserEdit;
    use axlauncher_storage::VersionPath;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    write_version(&game, "Pack", r#"{"id":"Pack"}"#);
    std::fs::write(game.version_path("Pack", VersionPath::ClientJar), b"jar").unwrap();
    std::fs::create_dir_all(game.version_path("Pack", VersionPath::LocalNatives)).unwrap();
    let owner = discover_root(&data, &InstanceRoot::Minecraft(root))
        .instances
        .pop()
        .unwrap();
    let files = owner.content_instance().unwrap().files(&data).unwrap();
    let recycle = BrowserEdit::Recycle(&game);
    for name in ["Pack.json", "PACK.JAR", "Pack-natives", "pack-natives/lib"] {
        let path = std::path::Path::new(name);
        assert_eq!(
            files.check_browser_edit(path, recycle).unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        files
            .check_browser_edit(path, BrowserEdit::CopyTo(temp.path()))
            .unwrap();
    }
    for name in ["other.jar", "mods/Pack.jar", "saves/Pack.json"] {
        files
            .check_browser_edit(std::path::Path::new(name), recycle)
            .unwrap();
    }
}

#[test]
fn shared_versions_keep_independent_artwork_and_reject_invalid_replacements() {
    use crate::desktop::{
        instance_discovery::discover_root,
        instance_model::InstanceRoot,
        instance_queries::{InstanceArt, load_artwork, save_artwork},
    };
    use axlauncher_storage::ManagedFile;
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let (root, game) = register_minecraft(&data, temp.path(), &lifecycle);
    for name in ["One", "Two"] {
        write_version(&game, name, &format!(r#"{{"id":"{name}"}}"#));
        let settings = ManagedFile::MinecraftInstanceSettings.path(&game.versions().join(name));
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(settings, r#"{"schema_version":1,"isolated":false}"#).unwrap();
    }
    let entries = discover_root(&data, &InstanceRoot::Minecraft(root)).instances;
    let [first, second] = entries.as_slice() else {
        panic!("expected two versions")
    };
    assert_eq!(first.location().working_directory(), game.root());
    let source = temp.path().join("cover.png");
    image::RgbaImage::new(64, 32).save(&source).unwrap();
    let kind = InstanceArt::Cover;
    let save = |path| {
        block_on(save_artwork(
            kind,
            &events,
            data.clone().into(),
            first.clone(),
            path,
        ))
    };
    let original = save(Some(source.clone())).unwrap().unwrap();
    assert!(kind.path(first.location().directory()).is_file());
    assert!(!kind.path(game.root()).exists());
    assert!(
        block_on(load_artwork(kind, &events, second))
            .unwrap()
            .is_none()
    );
    std::fs::write(&source, b"invalid").unwrap();
    assert!(save(Some(source)).is_err());
    assert_eq!(
        block_on(load_artwork(kind, &events, first)).unwrap(),
        Some(original)
    );
    save(None).unwrap();
    assert!(
        block_on(load_artwork(kind, &events, first))
            .unwrap()
            .is_none()
    );
}
