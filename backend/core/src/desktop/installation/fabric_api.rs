// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

use axlauncher_download_spi::{DownloadFailure, DownloadJob, DownloadPurpose, FileDownloader};
use axlauncher_spi::LoaderKind;
use axlauncher_spi::modrinth::{ProjectKey, ProjectVersions, Version, VersionFilters, VersionType};

use super::session::Target;

pub(in crate::desktop) const KIND: &str = "fabric-api";

const PROJECT: &str = "P7dR8mSH";
const LOADER: &str = "fabric";
const PAGE_SIZE: u8 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::desktop) struct FabricApiFile {
    pub version: String,
    pub file_name: String,
    pub url: String,
    pub sha1: Option<String>,
}

pub(in crate::desktop) fn needed(target: &Target) -> bool {
    target
        .loader()
        .is_some_and(|(primary, _)| primary == LoaderKind::Fabric)
}

pub(in crate::desktop) async fn resolve(
    game_version: &str,
) -> Result<Option<FabricApiFile>, String> {
    let catalog = crate::desktop::modrinth::DesktopModrinth;
    let project = ProjectKey::new(PROJECT).map_err(|error| error.to_string())?;
    let versions = catalog
        .list_versions(ProjectVersions {
            project,
            filters: VersionFilters {
                loaders: vec![LOADER.to_owned()],
                game_versions: vec![game_version.to_owned()],
                featured: None,
                version_type: Some(VersionType::Release),
                limit: Some(PAGE_SIZE),
                offset: None,
                include_changelog: false,
            },
        })
        .await
        .map_err(|error| error.to_string())?;
    Ok(select(&versions, game_version))
}

fn select(versions: &[Version], game_version: &str) -> Option<FabricApiFile> {
    let version = versions.iter().find(|version| {
        version
            .game_versions
            .iter()
            .any(|game| game == game_version)
    })?;
    let file = version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())?;
    Some(FabricApiFile {
        version: version.version_number.clone(),
        file_name: file.filename.clone(),
        url: file.url.clone(),
        sha1: file.hashes.sha1.clone(),
    })
}

pub(super) async fn install(
    downloader: &impl FileDownloader,
    file: &FabricApiFile,
    mods: &Path,
) -> Result<(), String> {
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

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/installation/fabric_api.rs"]
mod tests;
