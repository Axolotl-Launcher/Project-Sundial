// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::DataDir;

#[test]
fn scoped_documents_lock_beside_their_files() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    for (document, file_name, lock_name) in [
        (Document::Settings, "settings.json", "settings.lock"),
        (Document::Locations, "locations.json", "locations.lock"),
        (Document::JavaCatalog, "javas.json", "javas.lock"),
        (Document::Schematics, "schematics.json", "schematics.lock"),
        (Document::SeedMap, "seed-map.json", "seed-map.lock"),
        (
            Document::BannerDesigner,
            "banner-designer.json",
            "banner-designer.lock",
        ),
        (
            Document::RecipeGenerator,
            "recipe-generator.json",
            "recipe-generator.lock",
        ),
    ] {
        let directory = match document {
            Document::Settings | Document::Locations | Document::JavaCatalog => "settings",
            _ => "data",
        };
        let _guard = data.lock_document(document).unwrap();
        assert_eq!(
            data.document(document),
            root.path().join(directory).join(file_name)
        );
        assert!(root.path().join(directory).join(lock_name).is_file());
    }
}

#[test]
fn replacement_uses_an_instance_staging_folder_and_a_backup_beside_the_mod() {
    let instance = Path::new("example");
    let mods = instance.join("mods");
    assert_eq!(
        ManagedFile::InstanceContentStaging.path(instance),
        instance.join(".axl-staging")
    );
    assert_eq!(
        ManagedFile::ReplacedContent {
            file_name: "old.jar.disabled"
        }
        .path(&mods),
        mods.join("old.jar.disabled.axl-old")
    );
}

#[test]
fn ai_server_cache_files_use_managed_names() {
    let root = Path::new("cache-root");
    assert_eq!(
        ManagedFile::AiServerManifest.path(root),
        root.join("manifest.json")
    );
    assert_eq!(
        ManagedFile::AiServerIndex(&"a".repeat(64)).path(root),
        root.join("index-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json")
    );
    assert_eq!(
        ManagedFile::AiServerProvider("wafer.ai", &"b".repeat(64)).path(root),
        root.join("providers")
            .join("wafer.ai-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.json")
    );
    assert_eq!(
        ManagedFile::AiServerProviders.path(root),
        root.join("providers")
    );
    assert_eq!(
        ManagedFile::AiServerLock.path(root),
        root.join("cache.lock")
    );
}
