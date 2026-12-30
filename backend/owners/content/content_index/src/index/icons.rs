// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_domain::content::ProjectRef;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use axlauncher_storage::{AtomicFile, ManagedFile};
use md5::{Digest, Md5};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{IndexError, IndexSession};

mod validation;

use validation::{CachedIcon, InvalidIcon, check_cached_icon, discard_icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl IconFormat {
    const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Gif, Self::Webp];

    /// Image formats accepted for project icons, identified by their signatures.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Self::Png);
        }
        if bytes.starts_with(b"\xff\xd8\xff") {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")).then_some(Self::Webp)
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    fn stored(extension: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.extension() == extension)
    }
}

pub enum PreparedIcon {
    Image(IconFormat, Vec<u8>),
    Refused,
}

impl PreparedIcon {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        match IconFormat::sniff(&bytes) {
            Some(format) => Self::Image(format, bytes),
            None => Self::Refused,
        }
    }
}

impl IndexSession<'_> {
    // no-trace: index-session icon reuse check; refresh callers own the catalog and network spans.
    pub fn icon_needs(
        &self,
        projects: &[(ProjectRef, String)],
    ) -> Result<BTreeSet<ProjectRef>, IndexError> {
        let mut query = self.connection.prepare_cached(ICON_QUERY)?;
        let states = projects
            .iter()
            .map(|(project, url)| -> rusqlite::Result<_> {
                let cached = icon(&mut query, project)?;
                let state = check_cached_icon(self.icons(), project, cached.as_ref(), Some(url));
                Ok((project.clone(), state))
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        let needed: BTreeSet<_> = states
            .iter()
            .filter(|(_, state)| state.needed())
            .map(|(project, _)| project.clone())
            .collect();
        let invalid = states
            .into_iter()
            .filter_map(|(project, state)| state.invalid().map(|item| item.with_project(project)))
            .collect();
        self.discard_icons(invalid);
        Ok(needed)
    }

    // no-trace: index-session metadata lookup; the list renderer owns the caller span.
    pub fn project_icons(
        &self,
        projects: &[ProjectRef],
    ) -> Result<BTreeMap<ProjectRef, PathBuf>, IndexError> {
        let mut query = self.connection.prepare_cached(ICON_QUERY)?;
        let cached = projects
            .iter()
            .map(|project| -> rusqlite::Result<_> {
                let format = icon(&mut query, project)?.and_then(|cached| cached.format);
                Ok((project.clone(), format))
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        Ok(cached
            .into_iter()
            .filter_map(|(project, format)| icon_entry(self.icons(), project, format))
            .collect())
    }

    fn discard_icons(&self, invalid: Vec<InvalidIcon>) {
        for item in invalid {
            self.discard_and_log(item);
        }
    }

    fn discard_and_log(&self, item: InvalidIcon) {
        if let Err(error) = self.discard_icon(item) {
            tracing::warn!(
                error_kind = error.kind(),
                "failed to discard an invalid cached icon"
            );
        }
    }

    fn discard_icon(&self, item: InvalidIcon) -> Result<(), IndexError> {
        self.write(|transaction, _| discard_icon(transaction, self.icons(), &item))
    }

    pub fn store_icon(
        &self,
        project: &ProjectRef,
        url: &str,
        prepared: PreparedIcon,
    ) -> Result<(), IndexError> {
        self.write(|transaction, now| {
            commit(transaction, self.icons(), project, url, prepared, now)
        })?;
        self.prune_project_icons(project);
        Ok(())
    }

    pub(super) fn prune_project_icons(&self, project: &ProjectRef) {
        // Re-read the committed record under the writer lock. Another session may have replaced it.
        // The daily collection retries cleanup if a file is temporarily in use.
        let _ = self.write(|transaction, _| prune_project(transaction, self.icons(), project));
    }
}

pub(crate) fn commit(
    connection: &Connection,
    root: &Path,
    project: &ProjectRef,
    url: &str,
    prepared: PreparedIcon,
    now: i64,
) -> Result<(), IndexError> {
    let (extension, digest) = match prepared {
        PreparedIcon::Image(format, bytes) => {
            let destination = icon_path(root, project, format);
            let digest = hex::encode(Md5::digest(&bytes));
            let mut stage = AtomicFile::new(&destination)?;
            stage.file().write_all(&bytes)?;
            stage.commit(&destination)?;
            (Some(format.extension()), Some(digest))
        }
        PreparedIcon::Refused => (None, None),
    };
    connection
        .prepare_cached(
            "INSERT INTO project_icon (project_ref, source_url, extension, fetched_at, generation, digest) \
             VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT generation + 1 FROM project_icon WHERE project_ref = ?1), 1), ?5) \
             ON CONFLICT(project_ref) DO UPDATE SET source_url = excluded.source_url, \
             extension = excluded.extension, fetched_at = excluded.fetched_at, \
             digest = excluded.digest, generation = project_icon.generation + 1",
        )?
        .execute(params![project.as_str(), url, extension, now, digest])?;
    Ok(())
}

const ICON_QUERY: &str =
    "SELECT source_url, extension, generation, digest FROM project_icon WHERE project_ref = ?1";

fn icon(
    query: &mut rusqlite::Statement<'_>,
    project: &ProjectRef,
) -> rusqlite::Result<Option<CachedIcon>> {
    query
        .query_row([project.as_str()], |row| {
            let extension = row.get::<_, Option<String>>(1)?;
            Ok(CachedIcon {
                source_url: row.get(0)?,
                format: extension.as_deref().and_then(IconFormat::stored),
                generation: row.get(2)?,
                digest: row.get(3)?,
            })
        })
        .optional()
}

fn prune_project(
    connection: &Connection,
    root: &Path,
    project: &ProjectRef,
) -> Result<(), IndexError> {
    let mut query = connection.prepare_cached(ICON_QUERY)?;
    let kept = icon(&mut query, project)?.and_then(|cached| cached.format);
    for format in IconFormat::ALL
        .into_iter()
        .filter(|format| Some(*format) != kept)
    {
        remove_icon(icon_path(root, project, format))?;
    }
    Ok(())
}

pub(super) fn index_root(cache: &Path, index: &Path) -> PathBuf {
    let digest = hex::encode(Md5::digest(index.as_os_str().as_encoded_bytes()));
    ManagedFile::ContentIconIndex { digest: &digest }.path(cache)
}

pub(super) fn collect(connection: &Connection, root: &Path) -> Result<(), IndexError> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let mut query = connection.prepare_cached(
        "SELECT project_ref, extension FROM project_icon WHERE extension IS NOT NULL",
    )?;
    let paths = query
        .query_map([], |row| {
            let project = super::columns::project_ref(row, 0)?;
            let extension: String = row.get(1)?;
            Ok(IconFormat::stored(&extension).map(|format| icon_path(root, &project, format)))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let kept: BTreeSet<_> = paths.into_iter().flatten().collect();
    for entry in entries {
        remove_unreferenced(entry?, &kept)?;
    }
    Ok(())
}

fn remove_unreferenced(entry: std::fs::DirEntry, kept: &BTreeSet<PathBuf>) -> io::Result<()> {
    let path = entry.path();
    if !entry.file_type()?.is_file() || !managed_icon(&entry.file_name()) || kept.contains(&path) {
        return Ok(());
    }
    remove_icon(path)
}

fn icon_entry(
    root: &Path,
    project: ProjectRef,
    format: Option<IconFormat>,
) -> Option<(ProjectRef, PathBuf)> {
    let path = format.map(|format| icon_path(root, &project, format));
    path.map(|path| (project, path))
}

fn remove_icon(path: PathBuf) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn managed_icon(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.split_once('.'))
        .is_some_and(|(digest, extension)| {
            digest.len() == 32
                && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
                && IconFormat::stored(extension).is_some()
        })
}

fn icon_path(root: &Path, project: &ProjectRef, format: IconFormat) -> PathBuf {
    let digest = hex::encode(Md5::digest(project.as_str()));
    ManagedFile::ContentIcon {
        digest: &digest,
        extension: format.extension(),
    }
    .path(root)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/content/content_index/src/index/icons.rs"]
mod tests;
