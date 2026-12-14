// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use axlauncher_download_spi::{DownloadJob, ExtraDigest};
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

fn catalog_file(name: &str, slot: &str) -> VersionFile {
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

async fn save(
    files: &[VersionFile],
    target: &SaveTarget,
) -> Result<SaveReport, CatalogDownloadError> {
    let scratch = tempfile::tempdir().unwrap();
    let fetched = fetch(files, scratch.path(), |_| FakeTransfer).await;
    output::publish(files, fetched, target)
}

fn outcomes(report: &SaveReport) -> Vec<&SaveOutcome> {
    report.files.iter().map(|file| &file.outcome).collect()
}

#[tokio::test]
async fn folder_keeps_successful_files_under_free_names_and_reports_failures() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("lib.jar"), "user file").unwrap();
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
        fs::read_to_string(folder.path().join("lib.jar")).unwrap(),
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
