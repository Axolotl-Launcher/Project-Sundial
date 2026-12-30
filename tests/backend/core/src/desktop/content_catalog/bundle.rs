// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use axlauncher_download_spi::{DownloadJob, ExtraDigest};
use axlauncher_event::{BusConfig, EventBus};
use axlauncher_spi::modrinth;

use super::*;

const SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

/// Writes each source URL as the file body, or fails for URLs that name a failure.
struct FakeTransfer;

impl FileDownloader for FakeTransfer {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _digest: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        let url = job.sources.first().copied().unwrap_or_default();
        if url.contains("broken") {
            return Err(DownloadFailure::NotFound("HTTP 404".into()));
        }
        if url.contains("stopped") {
            return Err(DownloadFailure::Cancelled);
        }
        fs::write(job.destination, url).map_err(|error| error.to_string().into())
    }
}

pub(in crate::desktop::content_catalog) fn catalog_file(name: &str, slot: &str) -> VersionFile {
    VersionFile::modrinth(modrinth::VersionFile {
        filename: name.into(),
        url: format!("https://cdn.modrinth.com/data/{slot}/versions/v1/file.jar"),
        size: 3,
        primary: true,
        file_type: None,
        hashes: modrinth::VersionHashes {
            sha1: Some(SHA1.into()),
            sha512: None,
        },
    })
}

fn task() -> (DownloadCenter, crate::desktop::downloads::TaskOwner) {
    let bus = EventBus::new(BusConfig::default()).unwrap();
    let runtime = crate::desktop::DesktopRuntime::new(&tokio::runtime::Handle::current());
    let center = DownloadCenter::new(
        bus,
        &runtime,
        crate::desktop::composition::DesktopDrivers::desktop(),
    );
    let owner = center
        .begin(
            DownloadTaskKind::CatalogFile,
            "Bundle",
            &[StageKind::ContentFiles],
        )
        .unwrap();
    (center, owner)
}

async fn save(
    files: &[VersionFile],
    target: &SaveTarget,
) -> Result<SaveReport, CatalogDownloadError> {
    let scratch = tempfile::tempdir().unwrap();
    let requests = std::cell::Cell::new(0);
    let fetched = fetch(files, scratch.path(), |_| {
        requests.set(requests.get() + 1);
        FakeTransfer
    })
    .await;
    assert_eq!(
        requests.get(),
        files
            .iter()
            .filter(|file| file.suggested_name().is_some())
            .count()
    );
    let (center, owner) = task();
    let result = output::publish(files, fetched, target, &owner.stages());
    if result.as_ref().is_ok_and(SaveReport::is_complete) {
        assert!(!center.cancel(owner.id()));
    }
    owner.finish(task_outcome(&result));
    result
}

#[tokio::test]
async fn cancellation_after_fetch_prevents_folder_and_archive_publication() {
    let files = [catalog_file("mod.jar", "main")];
    let scratch = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let archive = folder.path().join("bundle.zip");
    fs::write(&archive, "original").unwrap();
    for target in [
        SaveTarget::Folder(folder.path().to_owned()),
        SaveTarget::Archive(archive.clone()),
    ] {
        let (center, owner) = task();
        let fetched = fetch(&files, scratch.path(), |_| FakeTransfer).await;
        assert!(center.cancel(owner.id()));
        let result = output::publish(&files, fetched, &target, &owner.stages());
        assert!(matches!(result, Err(CatalogDownloadError::Cancelled)));
        owner.finish(task_outcome(&result));
        assert_eq!(fs::read_to_string(&archive).unwrap(), "original");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}

fn outcomes(report: &SaveReport) -> Vec<&SaveOutcome> {
    report.files.iter().map(|file| &file.outcome).collect()
}

#[tokio::test]
async fn invalid_components_are_rejected_before_transfer_in_both_destinations() {
    for invalid in [
        "CON.jar",
        "nul.zip",
        "LPT1.txt",
        "CoM¹.bin",
        "CON .jar",
        "conin$.a.b",
        "",
        ".",
        "..",
        "a/b",
        "a\\b",
        "a:b",
        "a\nb",
        "a.",
        "a ",
    ] {
        let files = [
            catalog_file("console.jar", "first"),
            catalog_file(invalid, "invalid"),
            catalog_file("COM10.zip", "last"),
        ];
        assert_eq!(files[1].suggested_name(), None, "{invalid:?}");
        let folder = tempfile::tempdir().unwrap();
        let target = SaveTarget::Folder(folder.path().to_owned());
        let report = save(&files, &target).await.unwrap();
        assert!(matches!(outcomes(&report).as_slice(),
            [SaveOutcome::Saved(first), SaveOutcome::Failed(_), SaveOutcome::Saved(last)]
            if first.ends_with("console.jar") && last.ends_with("COM10.zip")));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
        assert_archive_unchanged(&files, folder.path().join("bundle.zip")).await;
    }
}

async fn assert_archive_unchanged(files: &[VersionFile], path: PathBuf) {
    for existing in [false, true] {
        if existing {
            fs::write(&path, "original").unwrap();
        }
        let report = save(files, &SaveTarget::Archive(path.clone()))
            .await
            .unwrap();
        assert!(matches!(
            outcomes(&report).as_slice(),
            [
                SaveOutcome::Discarded,
                SaveOutcome::Failed(_),
                SaveOutcome::Discarded
            ]
        ));
        assert_eq!(report.archive, None);
        if existing {
            assert_eq!(fs::read(&path).unwrap(), b"original");
        } else {
            assert!(!path.exists());
        }
    }
}

#[test]
fn archive_hints_require_a_portable_component() {
    assert_eq!(suggested_archive_name("a/b 1"), None);
    assert_eq!(suggested_archive_name("NUL.pack 1"), None);
    assert_eq!(
        suggested_archive_name("Pack 1").as_deref(),
        Some("Pack 1.zip")
    );
}

#[test]
fn portable_names_are_suggested_verbatim() {
    for name in ["console.jar", "COM10.zip", ".hidden", "客户端 + 1.0.jar"] {
        assert_eq!(catalog_file(name, "valid").suggested_name(), Some(name));
    }
}

#[tokio::test]
async fn folder_keeps_successful_files_under_free_names_and_reports_failures() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("Lib.jar"), "user file").unwrap();
    let files = [
        catalog_file("lib.jar", "first"),
        catalog_file("LIB.jar", "second"),
        catalog_file("api.jar", "broken"),
        catalog_file("bad:name.jar", "third"),
    ];
    let target = SaveTarget::Folder(folder.path().to_owned());
    let report = save(&files, &target).await.unwrap();

    let first = folder.path().join("lib (2).jar");
    let second = folder.path().join("LIB (3).jar");
    assert_eq!(
        outcomes(&report)[..2],
        [
            &SaveOutcome::Saved(first.clone()),
            &SaveOutcome::Saved(second.clone()),
        ]
    );
    assert_eq!(
        outcomes(&report)[2],
        &SaveOutcome::Failed("HTTP 404".into())
    );
    assert!(
        matches!(outcomes(&report)[3], SaveOutcome::Failed(error) if error.contains("bad:name.jar"))
    );
    assert_eq!(report.files[1].name, "LIB.jar");
    assert!(!report.is_complete());
    assert_eq!(report.archive, None);
    assert_eq!(
        fs::read_to_string(folder.path().join("Lib.jar")).unwrap(),
        "user file"
    );
    assert!(fs::read_to_string(first).unwrap().contains("/first/"));
    assert!(fs::read_to_string(second).unwrap().contains("/second/"));
}

#[tokio::test]
async fn archive_bundles_every_file_and_numbers_clashing_entries() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bundle.zip");
    let files = [
        catalog_file("mod.jar", "main"),
        catalog_file("lib.jar", "first"),
        catalog_file("Lib.jar", "second"),
    ];
    let report = save(&files, &SaveTarget::Archive(path.clone()))
        .await
        .unwrap();

    assert!(report.is_complete());
    assert_eq!(report.archive.as_deref(), Some(path.as_path()));
    assert_eq!(
        outcomes(&report),
        [
            &SaveOutcome::Bundled("mod.jar".into()),
            &SaveOutcome::Bundled("lib.jar".into()),
            &SaveOutcome::Bundled("Lib (2).jar".into()),
        ]
    );
    let mut archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
    assert_eq!(archive.len(), 3);
    let mut body = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("Lib (2).jar").unwrap(), &mut body).unwrap();
    assert!(body.contains("/second/"));
}

#[tokio::test]
async fn archive_is_not_written_when_any_file_fails() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bundle.zip");
    let files = [
        catalog_file("mod.jar", "main"),
        catalog_file("api.jar", "broken"),
    ];
    let report = save(&files, &SaveTarget::Archive(path.clone()))
        .await
        .unwrap();

    assert_eq!(
        outcomes(&report),
        [
            &SaveOutcome::Discarded,
            &SaveOutcome::Failed("HTTP 404".into()),
        ]
    );
    assert_eq!(report.archive, None);
    assert_eq!(
        report
            .unsaved()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        ["mod.jar", "api.jar"]
    );
    assert!(!path.exists());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn cancellation_is_reported_per_file_and_for_the_task() {
    let folder = tempfile::tempdir().unwrap();
    let files = [
        catalog_file("mod.jar", "main"),
        catalog_file("api.jar", "stopped"),
    ];
    let target = SaveTarget::Folder(folder.path().to_owned());
    let report = save(&files, &target).await;
    assert!(matches!(
        outcomes(report.as_ref().unwrap())[1],
        SaveOutcome::Cancelled
    ));
    assert_eq!(task_outcome(&report), TaskOutcome::Cancelled);

    let failed = save(&[catalog_file("api.jar", "broken")], &target).await;
    assert_eq!(task_outcome(&failed), TaskOutcome::Failed);
    let complete = save(&[catalog_file("mod.jar", "main")], &target).await;
    assert_eq!(task_outcome(&complete), TaskOutcome::Completed);
}
