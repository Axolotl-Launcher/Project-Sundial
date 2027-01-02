// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::{
    events::DesktopLifecycle, instance_discovery::discover_root, instance_model::InstanceRoot,
    settings::SettingsSnapshot,
};
use axlauncher_state::{MinecraftRoot, locations::update_locations, profile};
use std::{fs, path::Path};

fn external(parent: &Path, isolated: bool) -> (DataDir, Instance) {
    let data = DataDir::isolated(parent.join("launcher")).unwrap();
    let root = MinecraftRoot::new(parent.join(".minecraft"));
    let directory = root.path().join("versions/External");
    fs::create_dir_all(directory.join("AXLauncher")).unwrap();
    let version = r#"{
        "id":"External","clientVersion":"1.20.1",
        "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.14"}]
    }"#;
    fs::write(directory.join("External.json"), version).unwrap();
    fs::write(
        directory.join("AXLauncher/instance.json"),
        format!(r#"{{"schema_version":1,"isolated":{isolated},"memory":{{"maximum_mib":4096}}}}"#),
    )
    .unwrap();
    update_locations(&data, |locations| {
        locations.add_minecraft_root(root.clone());
        Ok(())
    })
    .unwrap();
    let instance = discover_root(&data, &InstanceRoot::Minecraft(root))
        .instances
        .remove(0);
    (data, instance)
}

#[test]
fn minecraft_upgrade_copies_game_data_from_the_active_directory_only() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    for isolated in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let (data, instance) = external(temp.path(), isolated);
        let service = DesktopInstanceUpgrade::new(data.clone().into(), &lifecycle.events());
        let source = DesktopInstanceUpgrade::source_game(&instance).unwrap();
        assert_eq!(source.minecraft(), "1.20.1");
        assert_eq!(source.loader(), Some(("fabric", Some("0.16.14"))));
        let location = instance.location();
        let game = location.working_directory();
        fs::create_dir_all(game.join("saves/World")).unwrap();
        fs::write(game.join("saves/World/level.dat"), b"world").unwrap();
        fs::write(game.join("options.txt"), b"settings").unwrap();
        fs::write(game.join("launcher_accounts.json"), b"private").unwrap();
        fs::write(game.join(".axlprofile"), b"foreign").unwrap();
        let content = instance.content_instance().unwrap();
        assert!(service.preview_upgrade(content.clone(), source).is_err());
        let plan = service
            .preview_upgrade(content, GameSelection::new("1.21.5"))
            .unwrap();
        assert_copy_only(&service, &plan);
        let (staged, copy, snapshot) = service.stage_upgrade(&plan, "Copy".into()).unwrap();
        assert!(snapshot.is_none());
        assert_eq!(copy.memory().unwrap().mib(), 4096);
        for name in [
            "AXLauncher",
            "versions",
            "External.json",
            "launcher_accounts.json",
            ".axlprofile",
        ] {
            assert!(!staged.directory().join(name).exists(), "{name}");
        }
        let published = service
            .publish_upgrade_copy(staged, copy, "1.21.5")
            .unwrap();
        assert_eq!(published.parent(), Some(data.path(DataPath::Profiles)));
        assert_eq!(profile::read(&published).unwrap().unwrap().name(), "Copy");
        assert_eq!(
            fs::read(published.join("saves/World/level.dat")).unwrap(),
            b"world"
        );
        assert_eq!(
            fs::read(published.join("options.txt")).unwrap(),
            b"settings"
        );
        assert_eq!(fs::read(game.join(".axlprofile")).unwrap(), b"foreign");
        assert_eq!(
            fs::read(game.join("saves/World/level.dat")).unwrap(),
            b"world"
        );
    }
}

#[test]
fn minecraft_upgrade_respects_a_shared_game_lock_and_root_removal() {
    let temp = tempfile::tempdir().unwrap();
    let (data, instance) = external(temp.path(), false);
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = DesktopInstanceUpgrade::new(data.clone().into(), &lifecycle.events());
    let plan = service
        .preview_upgrade(
            instance.content_instance().unwrap(),
            GameSelection::new("1.21.5"),
        )
        .unwrap();
    let location = instance.location();
    let playing = location
        .tree()
        .lock(axlauncher_storage::GameAccess::PlayContent(
            location.working_directory(),
        ))
        .unwrap();
    assert!(service.stage_upgrade(&plan, "Copy".into()).is_err());
    drop(playing);
    assert!(service.stage_upgrade(&plan, "Copy".into()).is_ok());
    update_locations(&data, |locations| {
        locations.remove_minecraft_root(location.registered_root().unwrap().id());
        Ok(())
    })
    .unwrap();
    assert!(service.stage_upgrade(&plan, "Copy".into()).is_err());
}

fn assert_copy_only(service: &DesktopInstanceUpgrade, plan: &InstanceUpgradePlan) {
    assert!(!plan.supports_in_place());
    let mode = InstanceUpgradeMode::InPlace {
        backup_name: "Backup".into(),
    };
    let result = service.upgrade(
        plan,
        "External".into(),
        mode,
        SettingsSnapshot::download_options(None),
        |_| panic!("in-place upgrade started"),
    );
    assert!(result.unwrap_err().contains("workspace copies"));
}

#[test]
fn minecraft_upgrade_rejects_a_stale_preview_before_publication() {
    let temp = tempfile::tempdir().unwrap();
    let (data, instance) = external(temp.path(), true);
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = DesktopInstanceUpgrade::new(data.clone().into(), &lifecycle.events());
    let plan = service
        .preview_upgrade(
            instance.content_instance().unwrap(),
            GameSelection::new("1.21.5"),
        )
        .unwrap();
    let directory = instance.location().directory();
    fs::create_dir(directory.join("mods")).unwrap();
    fs::write(directory.join("mods/added.jar"), b"new mod").unwrap();
    assert!(
        service
            .stage_upgrade(&plan, "Copy".into())
            .err()
            .unwrap()
            .contains("source mods changed")
    );
    fs::remove_file(directory.join("mods/added.jar")).unwrap();
    fs::write(
        directory.join("External.json"),
        r#"{"id":"External","clientVersion":"1.20.2"}"#,
    )
    .unwrap();
    assert!(
        service
            .stage_upgrade(&plan, "Copy".into())
            .err()
            .unwrap()
            .contains("instance changed")
    );
    assert!(
        profile::discover(data.path(DataPath::Profiles))
            .instances
            .is_empty()
    );
}

#[test]
fn carried_adjuncts_keep_pins_and_companions_on_the_same_version() {
    let source = profile::Game::new("1.21.1")
        .with_loader("fabric", Some("0.16.14".into()))
        .with_adjunct("optifine", Some("HD_U_I6".into()))
        .with_adjunct("fabric-api", Some("0.116.0".into()));
    let target = profile::Game::new("1.21.1").with_loader("fabric", Some("0.16.14".into()));

    let carried = carry_adjuncts(Some(&source), target);

    let adjuncts: Vec<_> = carried
        .adjuncts()
        .iter()
        .map(|loader| (loader.kind.clone(), loader.version.clone()))
        .collect();
    assert_eq!(
        adjuncts,
        [
            ("optifine".to_owned(), Some("HD_U_I6".to_owned())),
            ("fabric-api".to_owned(), Some("0.116.0".to_owned())),
        ]
    );
}

#[test]
fn carried_adjuncts_drop_pins_and_companions_on_a_new_version() {
    let source = profile::Game::new("1.21.1")
        .with_loader("fabric", Some("0.16.14".into()))
        .with_adjunct("optifine", Some("HD_U_I6".into()))
        .with_adjunct("fabric-api", Some("0.116.0".into()));
    let target = profile::Game::new("1.21.4").with_loader("fabric", Some("0.16.14".into()));

    let carried = carry_adjuncts(Some(&source), target);

    let adjuncts: Vec<_> = carried
        .adjuncts()
        .iter()
        .map(|loader| (loader.kind.clone(), loader.version.clone()))
        .collect();
    assert_eq!(adjuncts, [("optifine".to_owned(), None)]);
}
