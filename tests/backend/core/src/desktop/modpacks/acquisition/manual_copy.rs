// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;

use axlauncher_download_spi::{DownloadFailure, DownloadJob, ExtraDigest, FileDownloader};
use axlauncher_modpack::{InstallPlan, ModpackPlugin, PlanOptions};
use axlauncher_spi::curseforge::{CatalogError, File, FileHash, Links, Mod, ModpackCatalog};
use axlauncher_storage::DataDir;

use crate::desktop::modpacks::acquisition::{acquire, test_zip as zip};

struct BlockingDownloader;

impl FileDownloader for BlockingDownloader {
    async fn download(
        &self,
        _: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        std::future::pending().await
    }
}

/// A CurseForge pack whose only file has a SHA-1 but no automatic URL.
fn no_source_file() -> File {
    File {
        id: 1234005,
        mod_id: 21,
        game_id: 432,
        file_name: "example.jar".into(),
        display_name: "Example".into(),
        file_length: 3,
        is_available: true,
        download_url: None,
        game_versions: vec!["1.20.1".into()],
        file_date: None,
        file_fingerprint: None,
        release_type: None,
        download_count: None,
        is_server_pack: None,
        server_pack_file_id: None,
        sortable_game_versions: Vec::new(),
        dependencies: Vec::new(),
        hashes: vec![FileHash {
            algo: FileHash::SHA1,
            value: "a9993e364706816aba3e25717850c26c9cd0d89d".into(),
        }],
    }
}

fn no_distribution_mod() -> Mod {
    Mod {
        id: 21,
        game_id: 432,
        class_id: Some(6),
        allow_mod_distribution: Some(false),
        name: "Example".into(),
        slug: "example".into(),
        summary: "Fixture.".into(),
        links: Links {
            website_url: Some("https://www.curseforge.com/minecraft/mc-mods/example/".into()),
            wiki_url: None,
            issues_url: None,
            source_url: None,
        },
        authors: Vec::new(),
        logo: None,
        download_count: None,
        is_featured: None,
        date_created: None,
        date_modified: None,
        date_released: None,
        primary_category_id: None,
        main_file_id: None,
        latest_files: Vec::new(),
        latest_files_indexes: Vec::new(),
        categories: Vec::new(),
        screenshots: Vec::new(),
    }
}

struct NoSource;

impl ModpackCatalog for NoSource {
    async fn get_files(&self, _: &[u32]) -> Result<Vec<File>, CatalogError> {
        Ok(vec![no_source_file()])
    }

    async fn get_mods(&self, _: &[u32]) -> Result<Vec<Mod>, CatalogError> {
        Ok(vec![no_distribution_mod()])
    }
}

fn manual_plan(root: &Path) -> InstallPlan {
    let archive = root.join("manual.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    write!(
        zip,
        r#"{{"manifestType":"minecraftModpack","manifestVersion":1,"name":"Manual",
        "minecraft":{{"version":"1.20.1","modLoaders":[]}},
        "files":[{{"projectID":21,"fileID":1234005,"required":true}}],
        "overrides":"payload"}}"#
    )
    .unwrap();
    zip.finish().unwrap();
    let pack = ModpackPlugin::builtin().inspect(&archive).unwrap();
    let policy = PlanOptions::default().with_auto_download_restricted(false);
    futures::executor::block_on(pack.plan(&BTreeSet::new(), policy, &NoSource)).unwrap()
}

#[test]
fn a_verified_local_copy_is_reused_before_the_no_url_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let plan = manual_plan(temp.path());
    let file = &plan.downloads()[0];
    assert!(file.urls().is_empty());
    let hash = file.sha1().unwrap();
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let shared = data
        .global_share()
        .join("content/sha1")
        .join(&hash[..2])
        .join(hash);
    fs::create_dir_all(shared.parent().unwrap()).unwrap();
    fs::write(&shared, b"abc").unwrap();
    let linker = super::linker_for(&data);
    let staging = temp.path().join("staging");
    fs::create_dir_all(&staging).unwrap();

    let prompt =
        futures::executor::block_on(acquire(&BlockingDownloader, &linker, &staging, file)).unwrap();

    assert!(prompt.is_none());
    assert_eq!(fs::read(staging.join(file.path())).unwrap(), b"abc");
}

#[test]
fn an_unavailable_local_copy_still_asks_for_the_file() {
    let temp = tempfile::tempdir().unwrap();
    let plan = manual_plan(temp.path());
    let file = &plan.downloads()[0];
    let data = DataDir::isolated(temp.path().join("launcher")).unwrap();
    let linker = super::linker_for(&data);
    let staging = temp.path().join("staging");
    fs::create_dir_all(&staging).unwrap();

    let prompt =
        futures::executor::block_on(acquire(&BlockingDownloader, &linker, &staging, file)).unwrap();

    assert_eq!(prompt.unwrap().path(), "mods/example.jar");
}
