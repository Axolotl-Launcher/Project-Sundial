// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::{GameAccess, GameLayout, VersionPath};
use serde_json::{Value, json};

use super::*;

const BASE: &str = "1.20.1";
const VANILLA: &[u8] =
    b"{ \"id\": \"1.20.1\", \"mainClass\": \"vanilla.Main\", \"custom\": {\"keep\": true} }\n";

fn tree(temp: &tempfile::TempDir) -> GameDir {
    GameDir::new(
        temp.path(),
        GameLayout::Minecraft {
            launcher_cache: temp.path().to_owned(),
        },
    )
}

fn stage(tree: &GameDir, name: &str, loader: Option<&[u8]>) -> StagedInstance {
    let staged = StagedInstance::new(tree.clone(), name).unwrap();
    let root = staged.staging();
    fs::write(ManagedFile::MinecraftVanillaInput.path(root), VANILLA).unwrap();
    fs::write(
        ManagedFile::MinecraftStagedClient(name).path(root),
        b"client bytes",
    )
    .unwrap();
    if let Some(loader) = loader {
        fs::write(ManagedFile::MinecraftLoaderVersion.path(root), loader).unwrap();
    }
    staged
}

#[test]
fn publication_keeps_vanilla_bytes_for_an_unchanged_release_name() {
    let temp = tempfile::tempdir().unwrap();
    let game = tree(&temp);
    let _lock = game.lock(GameAccess::Install).unwrap();
    let staged = stage(&game, BASE, None);
    let held = staged.staging().to_owned();
    assert!(crate::discover(&game).unwrap().into_parts().0.is_empty());
    let final_dir = staged.publish(BASE).unwrap();
    assert_eq!(final_dir, game.versions().join(BASE));
    assert_eq!(
        fs::read(game.version_path(BASE, VersionPath::Document)).unwrap(),
        VANILLA
    );
    assert_eq!(
        fs::read(game.version_path(BASE, VersionPath::ClientJar)).unwrap(),
        b"client bytes"
    );
    assert!(!held.exists());
}

#[test]
fn a_named_vanilla_document_changes_only_the_id() {
    let mut expected: Value = serde_json::from_slice(VANILLA).unwrap();
    expected["id"] = json!("Custom");
    let temp = tempfile::tempdir().unwrap();
    let game = tree(&temp);
    let _lock = game.lock(GameAccess::Install).unwrap();
    let staged = stage(&game, "Custom", None);
    let published = staged.publish(BASE).unwrap();
    let result = fs::read(published.join("Custom.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&result).unwrap(), expected);
}

#[test]
fn publication_keeps_the_adapter_version_document() {
    let temp = tempfile::tempdir().unwrap();
    let game = tree(&temp);
    let _lock = game.lock(GameAccess::Install).unwrap();
    let loader = b"{ \"id\": \"Custom\", \"mainClass\": \"loader.Main\", \"custom\": true }\n";
    let staged = stage(&game, "Custom", Some(loader));
    let published = staged.publish(BASE).unwrap();
    assert_eq!(fs::read(published.join("Custom.json")).unwrap(), loader);
}

#[test]
fn a_cancelled_or_invalid_stage_leaves_no_version_and_preserves_existing_names() {
    let temp = tempfile::tempdir().unwrap();
    let game = tree(&temp);
    let _lock = game.lock(GameAccess::Install).unwrap();
    assert!(matches!(StagedInstance::new(game.clone(), "test/invalid"),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput));
    let cancelled = stage(&game, "cancelled", None);
    let held = cancelled.staging().to_owned();
    drop(cancelled);
    assert!(!held.exists());
    let invalid = stage(&game, "invalid", Some(b"bad JSON"));
    let held = invalid.staging().to_owned();
    assert!(invalid.publish(BASE).is_err());
    assert!(!held.exists());
    assert!(!game.versions().exists());

    let attempted = stage(&game, "collision", None);
    let expected = game.versions().join("collision");
    fs::create_dir_all(&expected).unwrap();
    fs::write(expected.join("owned"), b"original").unwrap();
    assert_eq!(
        attempted.publish(BASE).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(expected.join("owned")).unwrap(), b"original");
    assert!(StagedInstance::new(game, "collision").is_err());
}
