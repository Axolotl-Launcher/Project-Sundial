// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use axlauncher_domain::content::ProjectRef;
use rusqlite::{Transaction, params};

use super::{IconFormat, icon_path, remove_icon};
use crate::IndexError;

#[derive(Clone)]
pub(super) struct CachedIcon {
    pub(super) source_url: String,
    pub(super) format: Option<IconFormat>,
    pub(super) fetched_at: i64,
}

enum IconFile {
    Valid,
    Corrupt,
    Missing,
    Unavailable,
}

pub(super) struct InvalidIcon {
    pub(super) project: ProjectRef,
    pub(super) format: IconFormat,
    pub(super) source_url: String,
    pub(super) fetched_at: i64,
}

pub(super) enum CachedIconState {
    Valid(IconFormat),
    NotNeeded,
    Missing,
    Invalid {
        format: IconFormat,
        source_url: String,
        fetched_at: i64,
    },
    Unavailable,
}

impl CachedIconState {
    pub(super) fn valid(&self) -> Option<IconFormat> {
        match *self {
            Self::Valid(format) => Some(format),
            _ => None,
        }
    }

    pub(super) fn needed(&self) -> bool {
        matches!(self, Self::Missing | Self::Invalid { .. })
    }

    pub(super) fn invalid(self) -> Option<InvalidIconData> {
        match self {
            Self::Invalid {
                format,
                source_url,
                fetched_at,
            } => Some(InvalidIconData {
                format,
                source_url,
                fetched_at,
            }),
            _ => None,
        }
    }
}

pub(super) struct InvalidIconData {
    format: IconFormat,
    source_url: String,
    fetched_at: i64,
}

impl InvalidIconData {
    pub(super) fn with_project(self, project: ProjectRef) -> InvalidIcon {
        InvalidIcon {
            project,
            format: self.format,
            source_url: self.source_url,
            fetched_at: self.fetched_at,
        }
    }
}

pub(super) fn discard_icon(
    transaction: &Transaction<'_>,
    root: &Path,
    item: &InvalidIcon,
) -> Result<(), IndexError> {
    let removed = transaction.execute(
        "DELETE FROM project_icon WHERE project_ref = ?1 AND source_url = ?2 AND extension IS ?3 AND fetched_at = ?4",
        params![
            item.project.as_str(),
            item.source_url,
            item.format.extension(),
            item.fetched_at
        ],
    )?;
    if removed == 1 {
        remove_icon(icon_path(root, &item.project, item.format))?;
    }
    Ok(())
}

pub(super) fn check_cached_icon(
    root: &Path,
    project: &ProjectRef,
    cached: Option<&CachedIcon>,
    url: Option<&str>,
) -> CachedIconState {
    let Some(cached) = cached else {
        return CachedIconState::Missing;
    };
    if url.is_some_and(|url| cached.source_url != url) {
        return CachedIconState::Missing;
    }
    let Some(format) = cached.format else {
        return CachedIconState::NotNeeded;
    };
    match inspect_icon_file(root, project, format) {
        IconFile::Valid => CachedIconState::Valid(format),
        IconFile::Missing | IconFile::Corrupt => CachedIconState::Invalid {
            format,
            source_url: cached.source_url.clone(),
            fetched_at: cached.fetched_at,
        },
        IconFile::Unavailable => CachedIconState::Unavailable,
    }
}

fn inspect_icon_file(root: &Path, project: &ProjectRef, format: IconFormat) -> IconFile {
    let path = icon_path(root, project, format);
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return IconFile::Missing,
        Err(_) => return IconFile::Unavailable,
    };
    let mut prefix = [0u8; 12];
    let mut read = 0;
    while read < prefix.len() {
        match file.read(&mut prefix[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return IconFile::Unavailable,
        }
    }
    if IconFormat::sniff(&prefix[..read]) == Some(format) {
        IconFile::Valid
    } else {
        IconFile::Corrupt
    }
}
