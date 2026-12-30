// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs, path::PathBuf};

use axlauncher_download_spi::{DownloadFailure, DownloadJob, DownloadPurpose, ExtraDigest};
use axlauncher_scheduler_backend::Cancellation;
use axlauncher_storage::{DataPath, ManagedFile};
use tokio::sync::Notify;

use crate::desktop::{bootstrap::content_client, events::DesktopLifecycle};

use super::super::plan::{plan_fixture, plan_fixture_for};
use super::*;

struct Fixture {
    _root: tempfile::TempDir,
    lifecycle: DesktopLifecycle,
    instance: ContentInstance,
    data: DataDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::isolated(root.path()).unwrap();
        let profiles = data.path(DataPath::Profiles);
        profile::create(
            profiles,
            "Mods",
            profile::Game::new("1.21.11").with_loader("fabric", None),
        )
        .unwrap();
        let instance = ContentInstance::new(&profile::discover(profiles).instances.remove(0));
        Self {
            _root: root,
            lifecycle: DesktopLifecycle::start().unwrap(),
            instance,
            data,
        }
    }

    fn writer(&self) -> ContentWriter {
        ContentWriter {
            data: self.data.clone(),
            tasks: self.lifecycle.events().content_tasks().clone(),
        }
    }

    fn mods(&self) -> PathBuf {
        ManagedFile::InstanceMods.path(self.instance.directory())
    }
}

struct Download;

impl FileDownloader for Download {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        digest: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        assert_eq!(job.purpose, DownloadPurpose::ContentFile { batch: true });
        digest.unwrap().verify(&b"abc"[..]).unwrap();
        fs::write(job.destination, b"abc").unwrap();
        Ok(())
    }
}

#[tokio::test]
async fn the_finalizer_publishes_all_verified_files() {
    let fixture = Fixture::new();
    let plan = plan_fixture(fixture.instance.clone(), &["first", "second"]).await;
    let directory = fixture
        .instance
        .files(&fixture.data)
        .unwrap()
        .stage()
        .unwrap();
    download_all(&plan, directory.path(), [&Download, &Download])
        .await
        .unwrap();
    let writer = fixture.writer();
    let _hold = writer
        .tasks
        .admit_operation(fixture.instance.game_directory())
        .unwrap();
    let staged = StagedInstall {
        plan,
        directory: Some(directory),
    };
    let (_, outcome) = writer.commit_install(&fixture.instance, staged).unwrap();
    assert_eq!(
        outcome,
        OperationOutcome::Completed {
            succeeded: 2,
            failed: 0
        }
    );
    assert_eq!(fs::read(fixture.mods().join("first.jar")).unwrap(), b"abc");
    assert_eq!(fs::read(fixture.mods().join("second.jar")).unwrap(), b"abc");
}

#[tokio::test]
async fn the_finalizer_rejects_a_stale_review_without_publishing() {
    let fixture = Fixture::new();
    let plan = plan_fixture(fixture.instance.clone(), &["first", "second"]).await;
    let directory = fixture
        .instance
        .files(&fixture.data)
        .unwrap()
        .stage()
        .unwrap();
    download_all(&plan, directory.path(), [&Download, &Download])
        .await
        .unwrap();
    fs::create_dir(fixture.mods()).unwrap();
    fs::write(fixture.mods().join("external.jar"), b"external").unwrap();
    let writer = fixture.writer();
    let _hold = writer
        .tasks
        .admit_operation(fixture.instance.game_directory())
        .unwrap();
    assert!(matches!(
        writer.commit_install(
            &fixture.instance,
            StagedInstall {
                plan,
                directory: Some(directory)
            }
        ),
        Err(OperationError::Stale)
    ));
    assert_eq!(
        fs::read(fixture.mods().join("external.jar")).unwrap(),
        b"external"
    );
    assert_eq!(fs::read_dir(fixture.mods()).unwrap().count(), 1);
}

struct BlockedDownload<'a>(&'a Notify);

impl FileDownloader for BlockedDownload<'_> {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        fs::write(job.destination, b"ab").unwrap();
        self.0.notify_one();
        std::future::pending().await
    }
}

#[tokio::test]
async fn cancel_during_download_keeps_the_instance_untouched() {
    let fixture = Fixture::new();
    let plan = plan_fixture(fixture.instance.clone(), &["first"]).await;
    let directory = fixture
        .instance
        .files(&fixture.data)
        .unwrap()
        .stage()
        .unwrap();
    let started = Notify::new();
    let transfer = BlockedDownload(&started);
    let cancellation = Cancellation::default();
    let result = tokio::select! {
        () = cancellation.cancelled() => Err(OperationError::Cancelled),
        result = download_all(&plan, directory.path(), [&transfer, &transfer]) => result,
        () = started.notified() => { cancellation.cancel(); Err(OperationError::Cancelled) }
    };
    assert_eq!(result, Err(OperationError::Cancelled));
    drop(directory);
    assert!(!fixture.mods().exists());
}

#[tokio::test]
async fn the_desktop_query_and_install_share_the_reviewed_basis() {
    let fixture = Fixture::new();
    let client = content_client(&fixture.lifecycle.events()).bind(fixture.data.clone());
    let plan = client
        .plan(
            &fixture.instance,
            profile::ContentDestination::Mods,
            Vec::new(),
            Vec::new(),
        )
        .await
        .unwrap();
    assert!(plan.unresolved().is_empty());
    fs::create_dir(fixture.mods()).unwrap();
    let (operation, admission) = client.install(plan).unwrap();
    admission.await.unwrap();
    let (_, tasks) = fixture.lifecycle.events().download_center().snapshot();
    assert_eq!(tasks.len(), 1);
    let result = operation.result().await;
    assert!(matches!(result, Err(OperationError::Stale)));
}

#[tokio::test]
async fn resource_and_shader_plans_publish_only_into_their_reviewed_folders() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.mods()).unwrap();
    fs::write(fixture.mods().join("iris-release.jar"), b"iris").unwrap();
    for (destination, folder) in [
        (
            profile::ContentDestination::ResourcePacks,
            ManagedFile::InstanceResourcePacks,
        ),
        (
            profile::ContentDestination::ShaderPacks,
            ManagedFile::InstanceShaderPacks,
        ),
    ] {
        let plan = plan_fixture_for(fixture.instance.clone(), destination, &["pack"]).await;
        let directory = fixture
            .instance
            .files(&fixture.data)
            .unwrap()
            .stage()
            .unwrap();
        download_all(&plan, directory.path(), [&Download, &Download])
            .await
            .unwrap();
        let writer = fixture.writer();
        let _hold = writer
            .tasks
            .admit_operation(fixture.instance.game_directory())
            .unwrap();
        let staged = StagedInstall {
            plan,
            directory: Some(directory),
        };
        let (report, _) = writer.commit_install(&fixture.instance, staged).unwrap();
        assert_eq!(report.installed.len(), 1);
        assert_eq!(
            fs::read(folder.path(fixture.instance.directory()).join("pack.zip")).unwrap(),
            b"abc"
        );
    }
    assert!(!fixture.mods().join("pack.zip").exists());
}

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
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(body.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    crate::desktop::content::LocalArchive::inspect(path).unwrap()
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
    fs::write(fixture._root.path().join("stale.jar"), "changed").unwrap();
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
