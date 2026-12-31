// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::super::local::stage;
use super::*;

fn local(
    fixture: &Fixture,
    name: &str,
    entries: &[(&str, &str)],
) -> crate::desktop::content::LocalArchive {
    use std::io::Write;
    let path = fixture._root.path().join(name);
    let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, body) in entries {
        archive
            .start_file(
                *name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        archive.write_all(body.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    crate::desktop::content::LocalArchive::inspect(path, || false).unwrap()
}

#[tokio::test]
async fn drop_install_routes_mixed_archives_and_preserves_conflicts() {
    use profile::ContentDestination::{Mods, ResourcePacks, ShaderPacks};
    let fixture = Fixture::new();
    let client = content_client(&fixture.lifecycle.events()).bind(fixture.data.clone());
    let descriptor = [("fabric.mod.json", r#"{"id":"demo"}"#)];
    let item = local(&fixture, "new.zip", &descriptor);
    assert!(item.select(ShaderPacks).is_none());
    let shader = local(&fixture, "sky.jar", &[("shaders/main.fsh", "shader")]);
    let texture = local(
        &fixture,
        "snow.zip",
        &[
            ("pack.mcmeta", r#"{"pack":{}}"#),
            ("assets/example/snow.png", "png"),
        ],
    );
    let conflict = local(&fixture, "taken.jar", &descriptor);
    let changed = local(&fixture, "changed.jar", &descriptor);
    fs::write(fixture._root.path().join("changed.jar"), "changed").unwrap();
    fs::create_dir(fixture.mods()).unwrap();
    let existing = fixture.mods().join("Taken.jar.disabled");
    fs::write(&existing, "original").unwrap();
    let report = client
        .install_local(
            &fixture.instance,
            vec![
                item.select(Mods).unwrap(),
                shader.select(ShaderPacks).unwrap(),
                texture.select(ResourcePacks).unwrap(),
                conflict.select(Mods).unwrap(),
                changed.select(Mods).unwrap(),
                item.select(Mods).unwrap(),
            ],
        )
        .unwrap()
        .result()
        .await
        .unwrap()
        .report;
    assert_eq!(report.installed(), 3);
    assert_eq!(report.skipped().len(), 3);
    assert_eq!(fs::read(existing).unwrap(), b"original");
    assert!(!fixture.mods().join("taken.jar").exists());
    assert!(!fixture.mods().join("changed.jar").exists());
    for (source, relative) in [
        ("new.zip", "mods/new.jar"),
        ("sky.jar", "shaderpacks/sky.zip"),
        ("snow.zip", "resourcepacks/snow.zip"),
    ] {
        assert_eq!(
            fs::read(fixture._root.path().join(source)).unwrap(),
            fs::read(fixture.instance.directory().join(relative)).unwrap()
        );
    }
}

#[tokio::test]
async fn drop_data_pack_uses_only_the_chosen_world() {
    use profile::ContentDestination::DataPacks;
    let fixture = Fixture::new();
    let client = content_client(&fixture.lifecycle.events()).bind(fixture.data.clone());
    let saves = fixture.instance.directory().join("saves");
    for name in ["Lake", "Valley"] {
        let world = saves.join(name);
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), "world").unwrap();
    }
    let archive = local(
        &fixture,
        "garden.zip",
        &[
            ("pack.mcmeta", r#"{"pack":{"pack_format":48}}"#),
            ("data/garden/function/load.mcfunction", "say hello"),
        ],
    );
    let selection = archive.select(DataPacks("Valley".into())).unwrap();
    let report = client
        .install_local(&fixture.instance, vec![selection])
        .unwrap()
        .result()
        .await
        .unwrap()
        .report;
    assert_eq!(report.installed(), 1);
    assert!(!saves.join("Lake/datapacks").exists());
    assert_eq!(
        fs::read(fixture._root.path().join("garden.zip")).unwrap(),
        fs::read(saves.join("Valley/datapacks/garden.zip")).unwrap()
    );
}

#[tokio::test]
async fn drop_install_does_not_publish_a_changed_source() {
    use profile::ContentDestination::Mods;
    let fixture = Fixture::new();
    let client = content_client(&fixture.lifecycle.events()).bind(fixture.data.clone());
    let archive = local(
        &fixture,
        "stale.jar",
        &[("fabric.mod.json", r#"{"id":"before"}"#)],
    );
    let selection = archive.select(Mods).unwrap();
    let path = fixture._root.path().join("stale.jar");
    let before = fs::metadata(&path).unwrap();
    local(
        &fixture,
        "stale.jar",
        &[("fabric.mod.json", r#"{"id":"others"}"#)],
    );
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(before.modified().unwrap()).unwrap();
    assert_eq!(file.metadata().unwrap().len(), before.len());
    drop(file);
    let report = client
        .install_local(&fixture.instance, vec![selection])
        .unwrap()
        .result()
        .await
        .unwrap()
        .report;
    assert_eq!(report.installed(), 0);
    assert_eq!(report.skipped().len(), 1);
    assert!(!fixture.mods().join("stale.jar").exists());
}

#[tokio::test]
async fn cancelling_a_single_drop_during_copy_releases_staging_and_allows_retry() {
    use profile::ContentDestination::Mods;
    let fixture = Fixture::new();
    let archive = local(
        &fixture,
        "cancel.jar",
        &[("fabric.mod.json", r#"{"id":"demo"}"#)],
    );
    let item = archive.select(Mods).unwrap();
    let checks = std::cell::Cell::new(0);
    let result = stage(&fixture.data, &fixture.instance, vec![item.clone()], || {
        checks.set(checks.get() + 1);
        checks.get() >= 2
    });
    assert!(matches!(result, Err(OperationError::Cancelled)));
    assert!(!fixture.mods().join("cancel.jar").exists());
    let client = content_client(&fixture.lifecycle.events()).bind(fixture.data.clone());
    let report = client
        .install_local(&fixture.instance, vec![item])
        .unwrap()
        .result()
        .await
        .unwrap()
        .report;
    assert_eq!(report.installed(), 1);
}
