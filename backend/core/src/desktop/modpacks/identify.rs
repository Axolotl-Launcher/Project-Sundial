// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::desktop::settings::LauncherFolders;
use axlauncher_content_index::{fingerprint_file, hash_file};
use axlauncher_domain::{
    content::{Platform, ProjectRef, VersionRef},
    pack::PackLink,
};
use axlauncher_modpack::{ModpackPlugin, PackError, PackSource};
use axlauncher_spi::{
    curseforge::{File, FileHash, MINECRAFT_GAME_ID},
    modrinth::{HashAlgorithm, HashLookup, ProjectKey},
};
use axlauncher_storage::launcher_paths::{self, Launcher};
use axlauncher_worker::Cancellation;

use crate::desktop::modrinth::DesktopModrinth;

use super::{
    ModpackInspectView,
    artwork::ArtworkSource,
    blocking,
    types::{ArchiveStamp, LocalArchive},
};
use crate::desktop::{content_catalog::ProjectKind, curseforge::DesktopCurseForge};

pub(super) mod files;
#[cfg(windows)]
mod shell_link;

const LOOKUP_TIMEOUT: Duration = Duration::from_secs(12);

fn stamp(path: &Path) -> Option<ArchiveStamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(ArchiveStamp {
        size: metadata.len(),
        modified: metadata.modified().ok()?,
    })
}

pub enum DroppedFile {
    Pack(ModpackInspectView),
    Resource(crate::desktop::content::LocalArchive),
    Shortcut(&'static str),
    Launcher(LauncherFolders),
}

fn launcher_file(path: &Path) -> Option<Launcher> {
    let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
    if !path.extension().is_some_and(|ext| {
        ["exe", "jar", "appimage"]
            .iter()
            .any(|kind| ext.eq_ignore_ascii_case(kind))
    }) {
        return None;
    }
    [
        ("pcl", Launcher::Pcl),
        ("plain craft launcher", Launcher::Pcl),
        ("plaincraftlauncher", Launcher::Pcl),
        ("hmcl", Launcher::Hmcl),
        ("hello minecraft! launcher", Launcher::Hmcl),
        ("bakaxl", Launcher::Other),
        ("minecraftlauncher", Launcher::Other),
        ("minecraft launcher", Launcher::Other),
        ("minecraft-launcher", Launcher::Other),
    ]
    .into_iter()
    .find_map(|(name, launcher)| {
        stem.strip_prefix(name)
            .is_some_and(|suffix| {
                suffix
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphabetic())
            })
            .then_some(launcher)
    })
}

fn launcher_roots(
    directory: &Path,
    launcher: Launcher,
    cancelled: impl Fn() -> bool,
) -> DroppedFile {
    let mut groups = LauncherFolders::new();
    for candidate in launcher_paths::candidates(directory, launcher) {
        if cancelled() {
            break;
        }
        if !candidate
            .symlink_metadata()
            .is_ok_and(|meta| axlauncher_storage::is_real_directory(&meta))
        {
            continue;
        }
        let Ok(path) = axlauncher_storage::canonical_game_path(&candidate) else {
            continue;
        };
        if groups.contains_key(&path) {
            continue;
        }
        let Ok(entries) = axlauncher_minecraft_instances::import_folders(&path, &cancelled) else {
            continue;
        };
        let names: BTreeSet<_> = entries
            .into_iter()
            .filter_map(|(name, ready)| ready.then_some(name))
            .collect();
        if !names.is_empty() {
            groups.insert(path, names);
        }
    }
    DroppedFile::Launcher(groups)
}

const MAX_SHORTCUT_BYTES: u64 = 8192;

pub(super) fn inspect_drop(
    path: PathBuf,
    cancelled: impl Fn() -> bool,
) -> Result<DroppedFile, PackError> {
    use std::io::Read;
    if axlauncher_storage::is_real_directory(&path.symlink_metadata()?) {
        return Ok(launcher_roots(&path, Launcher::Other, cancelled));
    }
    let file = axlauncher_storage::open_selected_file(&path)?;
    #[cfg(windows)]
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
    {
        let mut bytes = Vec::new();
        let count = file.take(MAX_SHORTCUT_BYTES + 1).read_to_end(&mut bytes)?;
        if count as u64 > MAX_SHORTCUT_BYTES {
            return Err(PackError::UnknownFormat);
        }
        let target = shell_link::local_target(&bytes).ok_or(PackError::UnknownFormat)?;
        let launcher = launcher_file(&target).ok_or(PackError::UnknownFormat)?;
        axlauncher_storage::open_selected_file(&target)?;
        return target
            .parent()
            .map(|directory| launcher_roots(directory, launcher, cancelled))
            .ok_or(PackError::UnknownFormat);
    }
    if let Some(launcher) = launcher_file(&path)
        && let Some(directory) = path.parent()
    {
        return Ok(launcher_roots(directory, launcher, cancelled));
    }
    if path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("url") || extension.eq_ignore_ascii_case("desktop")
    }) {
        let mut text = String::new();
        file.take(MAX_SHORTCUT_BYTES + 1)
            .read_to_string(&mut text)?;
        let mut urls = text.lines().filter_map(|line| line.strip_prefix("URL="));
        if u64::try_from(text.len()).is_ok_and(|size| size <= MAX_SHORTCUT_BYTES)
            && let Some(url) = urls.next()
            && urls.next().is_none()
        {
            return axlauncher_accounts::dropped_server(url)
                .map(DroppedFile::Shortcut)
                .ok_or(PackError::UnknownFormat);
        }
        return Err(PackError::UnknownFormat);
    }
    match inspect(path.clone()) {
        Ok(pack) => Ok(DroppedFile::Pack(pack)),
        Err(PackError::UnknownFormat) => Ok(DroppedFile::Resource(
            crate::desktop::content::LocalArchive::inspect(path, cancelled)?,
        )),
        Err(error) => Err(error),
    }
}

pub(super) fn inspect(path: PathBuf) -> Result<ModpackInspectView, PackError> {
    let original = stamp(&path);
    let pack = ModpackPlugin::builtin().inspect(&path)?;
    let local = original
        .filter(|stamp_before| Some(*stamp_before) == stamp(&path))
        .map(|original| LocalArchive {
            path,
            original,
            source: pack.source(),
        });
    Ok(ModpackInspectView::new(pack, local))
}

pub(super) async fn find_link(
    archive: Option<LocalArchive>,
    options: BTreeSet<String>,
    cancel: Cancellation,
) -> Option<(PackLink, ArtworkSource)> {
    let archive = archive?;
    if archive.source == PackSource::MultiMc {
        return None;
    }
    let result = blocking(move || identify(archive, options, &cancel)).await;
    match result {
        Ok(Ok(link)) => link,
        Ok(Err(reason)) => {
            tracing::warn!(%reason, "could not identify a local modpack archive");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "local modpack identification was interrupted");
            None
        }
    }
}

fn identify(
    archive: LocalArchive,
    options: BTreeSet<String>,
    cancel: &Cancellation,
) -> Result<Option<(PackLink, ArtworkSource)>, String> {
    if stamp(&archive.path) != Some(archive.original) {
        return Ok(None);
    }
    let hashed =
        hash_file(&archive.path, || cancel.is_cancelled()).map_err(|error| error.to_string())?;
    let sha1 = hashed.sha1.to_string();
    let cancelled = || cancel.is_cancelled();
    let query = async {
        match archive.source {
            PackSource::Modrinth => match_modrinth(&sha1, hashed.size).await,
            PackSource::CurseForge => {
                let fingerprint =
                    fingerprint_file(&archive.path, Some(hashed.filtered_length), cancelled)
                        .map_err(|error| error.to_string())?;
                match_curseforge(fingerprint, &sha1, hashed.size).await
            }
            _ => Ok(None),
        }
    };
    let result = crate::desktop::on_current_runtime(async {
        tokio::select! {
            biased;
            () = cancel.cancelled() => Ok(None),
            result = tokio::time::timeout(LOOKUP_TIMEOUT, query) => result.map_err(|error| error.to_string())?,
        }
    }).map_err(|error| error.to_string())??;
    if stamp(&archive.path) != Some(archive.original) {
        return Ok(None);
    }
    result
        .map(|matched| matched.into_link(sha1, options))
        .transpose()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/modpacks/identify.rs"]
mod tests;

struct ArchiveMatch {
    artwork: ArtworkSource,
    project: ProjectRef,
    version: VersionRef,
    label: String,
    file_name: String,
}

impl ArchiveMatch {
    fn into_link(
        self,
        archive_sha1: String,
        options: BTreeSet<String>,
    ) -> Result<(PackLink, ArtworkSource), String> {
        let link = PackLink {
            project: self.project,
            version: self.version,
            version_label: self.label,
            file_name: self.file_name,
            archive_sha1,
            options,
        };
        link.validate()?;
        Ok((link, self.artwork))
    }
}

async fn match_modrinth(sha1: &str, size: u64) -> Result<Option<ArchiveMatch>, String> {
    use axlauncher_spi::modrinth::CatalogError;
    let service = DesktopModrinth;
    let version = service
        .version_by_hash(HashLookup {
            algorithm: HashAlgorithm::Sha1,
            hash: sha1.to_owned(),
            version: None,
        })
        .await;
    let version = match version {
        Ok(version) => version,
        Err(CatalogError::NotFound) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let Some(file) = version.files.iter().find(|file| {
        file.size == size
            && file
                .hashes
                .sha1
                .as_deref()
                .is_some_and(|hash| hash.eq_ignore_ascii_case(sha1))
    }) else {
        return Ok(None);
    };
    let key = ProjectKey::new(version.project_id.clone()).map_err(|error| error.to_string())?;
    let project = service
        .get_project(key)
        .await
        .map_err(|error| error.to_string())?;
    if project.id != version.project_id || project.project_type != "modpack" {
        return Ok(None);
    }
    Ok(Some(ArchiveMatch {
        artwork: ArtworkSource::modrinth(&project),
        project: ProjectRef::new(Platform::Modrinth, project.id),
        version: VersionRef::new(Platform::Modrinth, version.id),
        label: version.version_number,
        file_name: file.filename.clone(),
    }))
}

async fn match_curseforge(
    fingerprint: u32,
    sha1: &str,
    size: u64,
) -> Result<Option<ArchiveMatch>, String> {
    let mut matches = DesktopCurseForge
        .match_fingerprints(&[fingerprint])
        .await
        .map_err(|error| error.to_string())?;
    let files = matches.remove(&fingerprint).unwrap_or_default();
    let mut candidates = files.iter().filter(|file| forge_match(file, sha1, size));
    let Some(file) = candidates.next() else {
        return Ok(None);
    };
    if candidates.any(|other| (other.mod_id, other.id) != (file.mod_id, file.id)) {
        return Ok(None);
    }
    let project = DesktopCurseForge
        .get_mod(file.mod_id)
        .await
        .map_err(|error| error.to_string())?;
    if project.id != file.mod_id
        || project.game_id != MINECRAFT_GAME_ID
        || project.class_id != Some(ProjectKind::Modpack.curseforge_class())
    {
        return Ok(None);
    }
    Ok(Some(ArchiveMatch {
        artwork: ArtworkSource::curseforge(&project),
        project: ProjectRef::new(Platform::CurseForge, file.mod_id),
        version: VersionRef::new(Platform::CurseForge, file.id),
        label: file.display_name.clone(),
        file_name: file.file_name.clone(),
    }))
}

fn forge_match(file: &File, sha1: &str, size: u64) -> bool {
    file.game_id == MINECRAFT_GAME_ID
        && file.is_server_pack != Some(true)
        && file.file_length == size
        && file
            .hashes
            .iter()
            .find(|hash| hash.algo == FileHash::SHA1)
            .is_none_or(|hash| hash.value.eq_ignore_ascii_case(sha1))
}
