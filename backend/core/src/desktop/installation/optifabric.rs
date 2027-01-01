// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

use axlauncher_download_spi::{DownloadFailure, DownloadJob, DownloadPurpose, FileDownloader};
use axlauncher_spi::LoaderKind;
use axlauncher_spi::curseforge::{FileFilters, PageRequest};

use super::session::Target;

pub(in crate::desktop) const PROJECT_ID: u32 = 322385;

const FILE_PAGE_SIZE: u8 = 50;

const OPTIFABRIC_KIND: &str = "optifabric";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::desktop) struct OptiFabricFile {
    pub id: u32,
    pub file_name: String,
    pub url: String,
    pub sha1: Option<String>,
}

pub(in crate::desktop) fn kind_name() -> &'static str {
    OPTIFABRIC_KIND
}

pub(in crate::desktop) fn needed(target: &Target) -> bool {
    target.loader().is_some_and(|(primary, _)| {
        crate::desktop::loader_support::optifabric_required(primary, LoaderKind::OptiFine)
    }) && target
        .adjuncts()
        .any(|adjunct| adjunct.kind == LoaderKind::OptiFine)
}

pub(in crate::desktop) async fn resolve(
    game_version: &str,
) -> Result<Option<OptiFabricFile>, String> {
    let catalog = crate::desktop::curseforge::DesktopCurseForge;
    if !catalog.is_configured() {
        return Err("OptiFabric downloads need a CurseForge API key.".into());
    }
    let page = catalog
        .list_files_filtered(
            PROJECT_ID,
            PageRequest::new(0, FILE_PAGE_SIZE).map_err(|error| error.to_string())?,
            &FileFilters {
                game_version: Some(game_version.to_owned()),
                loader: None,
                game_version_type_id: None,
            },
        )
        .await
        .map_err(|error| error.to_string())?;
    let Some(file) = page.into_items().into_iter().find(|file| {
        file.is_available
            && axlauncher_domain::is_portable_directory_name(&file.file_name)
            && file
                .game_versions
                .iter()
                .any(|version| version == game_version)
    }) else {
        return Ok(None);
    };
    let url = match file.download_url.filter(|url| !url.is_empty()) {
        Some(url) => url,
        None => catalog
            .download_url(PROJECT_ID, file.id)
            .await
            .map_err(|error| error.to_string())?
            .map(|url| url.to_string())
            .ok_or("OptiFabric has no download URL.")?,
    };
    let sha1 = file
        .hashes
        .iter()
        .find(|hash| hash.algo == crate::desktop::curseforge::FileHash::SHA1)
        .map(|hash| hash.value.clone());
    Ok(Some(OptiFabricFile {
        id: file.id,
        file_name: file.file_name,
        url,
        sha1,
    }))
}

pub(super) async fn install(
    downloader: &impl FileDownloader,
    file: &OptiFabricFile,
    mods: &Path,
) -> Result<(), String> {
    if !axlauncher_domain::is_portable_directory_name(&file.file_name) {
        return Err(format!(
            "The OptiFabric file name {} is not usable.",
            file.file_name
        ));
    }
    let destination = mods.join(&file.file_name);
    downloader
        .download(
            DownloadJob {
                sources: &[file.url.as_str()],
                destination: &destination,
                sha1: file.sha1.as_deref(),
                sha1_alternatives: &[],
                size: None,
                purpose: DownloadPurpose::ContentFile { batch: false },
            },
            None,
        )
        .await
        .map_err(|error: DownloadFailure| error.to_string())
}
